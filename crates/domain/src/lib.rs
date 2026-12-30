//! Core financial types and rules for posted portfolio activity.

use std::fmt;

use rust_decimal::{Decimal, RoundingStrategy};
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FinancialError {
    InvalidCurrency,
    InvalidAmount,
    InvalidFxRate,
    ReportingCurrencyRateMustBeOne,
    InsufficientPosition,
    EmptyPosition,
    InvalidPosition,
    SameCurrencyTransferMustMatch,
}

impl fmt::Display for FinancialError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let message = match self {
            Self::InvalidCurrency => "currency must be a three-letter uppercase code",
            Self::InvalidAmount => "amounts, prices, fees, and quantities must be valid",
            Self::InvalidFxRate => "FX rate must be greater than zero",
            Self::ReportingCurrencyRateMustBeOne => {
                "the reporting currency must use an FX rate of one"
            }
            Self::InsufficientPosition => "the position does not contain enough quantity",
            Self::EmptyPosition => "the position is empty",
            Self::InvalidPosition => "position quantity and cost basis are inconsistent",
            Self::SameCurrencyTransferMustMatch => {
                "a same-currency transfer must have equal source and destination amounts"
            }
        };
        f.write_str(message)
    }
}

impl std::error::Error for FinancialError {}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Currency(String);

impl Currency {
    pub fn new(code: impl Into<String>) -> Result<Self, FinancialError> {
        let code = code.into();
        if code.len() != 3 || !code.bytes().all(|byte| byte.is_ascii_uppercase()) {
            return Err(FinancialError::InvalidCurrency);
        }
        Ok(Self(code))
    }

    pub fn code(&self) -> &str {
        &self.0
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Position {
    pub quantity: Decimal,
    pub cost_basis: Decimal,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TradeSide {
    Buy,
    Sell,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Trade {
    pub side: TradeSide,
    pub quantity: Decimal,
    pub unit_price: Decimal,
    pub fees: Decimal,
    pub currency: Currency,
    /// Units of portfolio reporting currency for one unit of trade currency.
    pub fx_rate_to_reporting: Decimal,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LedgerAccount {
    Cash,
    Investment,
    Capital,
    RealizedProfitAndLoss,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LedgerLine {
    pub account: LedgerAccount,
    pub account_id: Uuid,
    pub asset_id: Option<Uuid>,
    pub currency: Currency,
    /// Signed amount in `currency`.
    pub amount: Decimal,
    /// Signed amount in the portfolio reporting currency.
    pub reporting_amount: Decimal,
    /// Signed asset quantity movement; zero for cash and capital lines.
    pub quantity_delta: Decimal,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Posting {
    pub position: Position,
    pub cash_change: Decimal,
    pub reporting_cash_change: Decimal,
    /// Profit is positive; loss is negative. Zero for non-trade activities.
    pub realized_pnl: Decimal,
    pub lines: Vec<LedgerLine>,
}

pub fn apply_trade(
    account_id: Uuid,
    asset_id: Uuid,
    position: &Position,
    trade: &Trade,
    reporting_currency: &Currency,
) -> Result<Posting, FinancialError> {
    validate_position(position)?;
    validate_fx(
        &trade.currency,
        reporting_currency,
        trade.fx_rate_to_reporting,
    )?;
    if trade.quantity <= Decimal::ZERO
        || trade.unit_price <= Decimal::ZERO
        || trade.fees < Decimal::ZERO
    {
        return Err(FinancialError::InvalidAmount);
    }

    let gross = checked(trade.quantity.checked_mul(trade.unit_price))?;
    let (cash_change, basis_change, realized_pnl, quantity_change) = match trade.side {
        TradeSide::Buy => {
            let total_cost = checked(gross.checked_add(trade.fees))?;
            let cost = reporting_value(total_cost, trade.fx_rate_to_reporting)?;
            (negate(total_cost), cost, Decimal::ZERO, trade.quantity)
        }
        TradeSide::Sell => {
            if trade.quantity > position.quantity {
                return Err(FinancialError::InsufficientPosition);
            }
            let basis_removed = if trade.quantity == position.quantity {
                position.cost_basis
            } else {
                round_reporting(checked(
                    position
                        .cost_basis
                        .checked_mul(trade.quantity)
                        .and_then(|value| value.checked_div(position.quantity)),
                )?)
            };
            let net_proceeds = checked(gross.checked_sub(trade.fees))?;
            let reporting_proceeds = reporting_value(net_proceeds, trade.fx_rate_to_reporting)?;
            let realized_pnl = checked(reporting_proceeds.checked_sub(basis_removed))?;
            (
                net_proceeds,
                negate(basis_removed),
                realized_pnl,
                negate(trade.quantity),
            )
        }
    };

    let reporting_cash_change = reporting_value(cash_change, trade.fx_rate_to_reporting)?;
    let next_position = Position {
        quantity: checked(position.quantity.checked_add(quantity_change))?,
        cost_basis: round_reporting(checked(position.cost_basis.checked_add(basis_change))?),
    };
    let mut lines = vec![
        LedgerLine {
            account: LedgerAccount::Cash,
            account_id,
            asset_id: None,
            currency: trade.currency.clone(),
            amount: cash_change,
            reporting_amount: reporting_cash_change,
            quantity_delta: Decimal::ZERO,
        },
        LedgerLine {
            account: LedgerAccount::Investment,
            account_id,
            asset_id: Some(asset_id),
            currency: reporting_currency.clone(),
            amount: basis_change,
            reporting_amount: basis_change,
            quantity_delta: quantity_change,
        },
    ];
    if trade.side == TradeSide::Sell {
        lines.push(LedgerLine {
            account: LedgerAccount::RealizedProfitAndLoss,
            account_id,
            asset_id: Some(asset_id),
            currency: reporting_currency.clone(),
            amount: negate(realized_pnl),
            reporting_amount: negate(realized_pnl),
            quantity_delta: Decimal::ZERO,
        });
    }

    Ok(Posting {
        position: next_position,
        cash_change,
        reporting_cash_change,
        realized_pnl,
        lines,
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CashMovementKind {
    Deposit,
    Withdrawal,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CashMovement {
    pub kind: CashMovementKind,
    pub amount: Decimal,
    pub currency: Currency,
    pub fx_rate_to_reporting: Decimal,
}

pub fn apply_cash_movement(
    account_id: Uuid,
    movement: &CashMovement,
    reporting_currency: &Currency,
) -> Result<Posting, FinancialError> {
    validate_fx(
        &movement.currency,
        reporting_currency,
        movement.fx_rate_to_reporting,
    )?;
    if movement.amount <= Decimal::ZERO {
        return Err(FinancialError::InvalidAmount);
    }

    let direction = match movement.kind {
        CashMovementKind::Deposit => Decimal::ONE,
        CashMovementKind::Withdrawal => -Decimal::ONE,
    };
    let cash_change = checked(movement.amount.checked_mul(direction))?;
    let reporting_cash_change = reporting_value(cash_change, movement.fx_rate_to_reporting)?;
    let lines = vec![
        LedgerLine {
            account: LedgerAccount::Cash,
            account_id,
            asset_id: None,
            currency: movement.currency.clone(),
            amount: cash_change,
            reporting_amount: reporting_cash_change,
            quantity_delta: Decimal::ZERO,
        },
        LedgerLine {
            account: LedgerAccount::Capital,
            account_id,
            asset_id: None,
            currency: reporting_currency.clone(),
            amount: negate(reporting_cash_change),
            reporting_amount: negate(reporting_cash_change),
            quantity_delta: Decimal::ZERO,
        },
    ];

    Ok(Posting {
        position: Position::default(),
        cash_change,
        reporting_cash_change,
        realized_pnl: Decimal::ZERO,
        lines,
    })
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TransferPosting {
    pub source_position: Position,
    pub destination_position: Position,
    pub lines: Vec<LedgerLine>,
}

pub fn apply_transfer(
    source_account_id: Uuid,
    destination_account_id: Uuid,
    asset_id: Uuid,
    source: &Position,
    destination: &Position,
    quantity: Decimal,
    reporting_currency: &Currency,
) -> Result<TransferPosting, FinancialError> {
    validate_position(source)?;
    validate_position(destination)?;
    if quantity <= Decimal::ZERO {
        return Err(FinancialError::InvalidAmount);
    }
    if quantity > source.quantity {
        return Err(FinancialError::InsufficientPosition);
    }

    let basis_moved = if quantity == source.quantity {
        source.cost_basis
    } else {
        round_reporting(checked(
            source
                .cost_basis
                .checked_mul(quantity)
                .and_then(|value| value.checked_div(source.quantity)),
        )?)
    };
    let source_basis = round_reporting(checked(source.cost_basis.checked_sub(basis_moved))?);
    let destination_basis =
        round_reporting(checked(destination.cost_basis.checked_add(basis_moved))?);
    let lines = vec![
        LedgerLine {
            account: LedgerAccount::Investment,
            account_id: source_account_id,
            asset_id: Some(asset_id),
            currency: reporting_currency.clone(),
            amount: negate(basis_moved),
            reporting_amount: negate(basis_moved),
            quantity_delta: negate(quantity),
        },
        LedgerLine {
            account: LedgerAccount::Investment,
            account_id: destination_account_id,
            asset_id: Some(asset_id),
            currency: reporting_currency.clone(),
            amount: basis_moved,
            reporting_amount: basis_moved,
            quantity_delta: quantity,
        },
    ];

    Ok(TransferPosting {
        source_position: Position {
            quantity: checked(source.quantity.checked_sub(quantity))?,
            cost_basis: source_basis,
        },
        destination_position: Position {
            quantity: checked(destination.quantity.checked_add(quantity))?,
            cost_basis: destination_basis,
        },
        lines,
    })
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SplitPosting {
    pub position: Position,
    pub lines: Vec<LedgerLine>,
}

pub fn apply_split(
    account_id: Uuid,
    asset_id: Uuid,
    position: &Position,
    factor: Decimal,
    reporting_currency: &Currency,
) -> Result<SplitPosting, FinancialError> {
    validate_position(position)?;
    if position.quantity <= Decimal::ZERO {
        return Err(FinancialError::EmptyPosition);
    }
    if factor <= Decimal::ZERO || factor == Decimal::ONE {
        return Err(FinancialError::InvalidAmount);
    }

    let factor_change = checked(factor.checked_sub(Decimal::ONE))?;
    let quantity_change = checked(position.quantity.checked_mul(factor_change))?;
    Ok(SplitPosting {
        position: Position {
            quantity: checked(position.quantity.checked_add(quantity_change))?,
            cost_basis: position.cost_basis,
        },
        lines: vec![LedgerLine {
            account: LedgerAccount::Investment,
            account_id,
            asset_id: Some(asset_id),
            currency: reporting_currency.clone(),
            amount: Decimal::ZERO,
            reporting_amount: Decimal::ZERO,
            quantity_delta: quantity_change,
        }],
    })
}

// Keep both currency amounts and rates explicit at this financial boundary.
#[allow(clippy::too_many_arguments)]
pub fn apply_currency_transfer(
    source_account_id: Uuid,
    source_amount: Decimal,
    source_currency: Currency,
    source_fx_rate: Decimal,
    destination_account_id: Uuid,
    destination_amount: Decimal,
    destination_currency: Currency,
    destination_fx_rate: Decimal,
    reporting_currency: &Currency,
) -> Result<Posting, FinancialError> {
    validate_fx(&source_currency, reporting_currency, source_fx_rate)?;
    validate_fx(
        &destination_currency,
        reporting_currency,
        destination_fx_rate,
    )?;
    if source_amount <= Decimal::ZERO || destination_amount <= Decimal::ZERO {
        return Err(FinancialError::InvalidAmount);
    }
    if source_currency == destination_currency
        && (source_amount != destination_amount || source_fx_rate != destination_fx_rate)
    {
        return Err(FinancialError::SameCurrencyTransferMustMatch);
    }

    let source_value = reporting_value(source_amount, source_fx_rate)?;
    let destination_value = reporting_value(destination_amount, destination_fx_rate)?;
    let realized_pnl = checked(destination_value.checked_sub(source_value))?;
    let lines = vec![
        LedgerLine {
            account: LedgerAccount::Cash,
            account_id: source_account_id,
            asset_id: None,
            currency: source_currency,
            amount: negate(source_amount),
            reporting_amount: negate(source_value),
            quantity_delta: Decimal::ZERO,
        },
        LedgerLine {
            account: LedgerAccount::Cash,
            account_id: destination_account_id,
            asset_id: None,
            currency: destination_currency,
            amount: destination_amount,
            reporting_amount: destination_value,
            quantity_delta: Decimal::ZERO,
        },
        LedgerLine {
            account: LedgerAccount::RealizedProfitAndLoss,
            account_id: source_account_id,
            asset_id: None,
            currency: reporting_currency.clone(),
            amount: negate(realized_pnl),
            reporting_amount: negate(realized_pnl),
            quantity_delta: Decimal::ZERO,
        },
    ];

    Ok(Posting {
        position: Position::default(),
        cash_change: checked(destination_amount.checked_sub(source_amount))?,
        reporting_cash_change: checked(destination_value.checked_sub(source_value))?,
        realized_pnl,
        lines,
    })
}

pub fn reverse_journal(lines: &[LedgerLine]) -> Result<Vec<LedgerLine>, FinancialError> {
    lines
        .iter()
        .map(|line| {
            Ok(LedgerLine {
                account: line.account,
                account_id: line.account_id,
                asset_id: line.asset_id,
                currency: line.currency.clone(),
                amount: negate(line.amount),
                reporting_amount: negate(line.reporting_amount),
                quantity_delta: negate(line.quantity_delta),
            })
        })
        .collect()
}

fn validate_position(position: &Position) -> Result<(), FinancialError> {
    if position.quantity < Decimal::ZERO || position.cost_basis < Decimal::ZERO {
        return Err(FinancialError::InvalidPosition);
    }
    if position.quantity.is_zero() && !position.cost_basis.is_zero() {
        return Err(FinancialError::InvalidPosition);
    }
    Ok(())
}

fn validate_fx(
    transaction_currency: &Currency,
    reporting_currency: &Currency,
    rate: Decimal,
) -> Result<(), FinancialError> {
    if rate <= Decimal::ZERO {
        return Err(FinancialError::InvalidFxRate);
    }
    if transaction_currency == reporting_currency && rate != Decimal::ONE {
        return Err(FinancialError::ReportingCurrencyRateMustBeOne);
    }
    Ok(())
}

fn round_reporting(value: Decimal) -> Decimal {
    value.round_dp_with_strategy(2, RoundingStrategy::MidpointAwayFromZero)
}

fn reporting_value(amount: Decimal, rate: Decimal) -> Result<Decimal, FinancialError> {
    Ok(round_reporting(checked(amount.checked_mul(rate))?))
}

fn checked(value: Option<Decimal>) -> Result<Decimal, FinancialError> {
    value.ok_or(FinancialError::InvalidAmount)
}

fn negate(value: Decimal) -> Decimal {
    -value
}

#[cfg(test)]
mod tests {
    use rust_decimal::Decimal;
    use uuid::Uuid;

    use super::{
        CashMovement, CashMovementKind, Currency, Position, Trade, TradeSide, apply_cash_movement,
        apply_split, apply_trade, apply_transfer, reverse_journal,
    };

    fn d(value: &str) -> Decimal {
        value.parse().unwrap()
    }

    fn usd() -> Currency {
        Currency::new("USD").unwrap()
    }

    fn account_id() -> Uuid {
        Uuid::from_u128(1)
    }

    fn other_account_id() -> Uuid {
        Uuid::from_u128(2)
    }

    fn asset_id() -> Uuid {
        Uuid::from_u128(3)
    }

    #[test]
    fn buy_fees_are_added_to_weighted_average_cost_basis() {
        let posting = apply_trade(
            account_id(),
            asset_id(),
            &Position::default(),
            &Trade {
                side: TradeSide::Buy,
                quantity: d("10"),
                unit_price: d("10"),
                fees: d("2"),
                currency: usd(),
                fx_rate_to_reporting: d("1"),
            },
            &usd(),
        )
        .unwrap();

        assert_eq!(posting.position.quantity, d("10"));
        assert_eq!(posting.position.cost_basis, d("102.00"));
        assert_eq!(posting.cash_change, d("-102"));
        assert_eq!(
            posting
                .lines
                .iter()
                .map(|line| line.reporting_amount)
                .sum::<Decimal>(),
            d("0")
        );
    }

    #[test]
    fn reporting_values_round_half_cents_away_from_zero() {
        let posting = apply_trade(
            account_id(),
            asset_id(),
            &Position::default(),
            &Trade {
                side: TradeSide::Buy,
                quantity: d("1"),
                unit_price: d("1.005"),
                fees: d("0"),
                currency: usd(),
                fx_rate_to_reporting: d("1"),
            },
            &usd(),
        )
        .unwrap();

        assert_eq!(posting.position.cost_basis, d("1.01"));
    }

    #[test]
    fn decimal_overflow_is_returned_as_an_error() {
        let result = apply_trade(
            account_id(),
            asset_id(),
            &Position::default(),
            &Trade {
                side: TradeSide::Buy,
                quantity: Decimal::MAX,
                unit_price: Decimal::MAX,
                fees: Decimal::ZERO,
                currency: usd(),
                fx_rate_to_reporting: Decimal::ONE,
            },
            &usd(),
        );

        assert!(result.is_err());
    }

    #[test]
    fn partial_sale_uses_weighted_basis_and_deducts_sell_fees_from_proceeds() {
        let first_buy = apply_trade(
            account_id(),
            asset_id(),
            &Position::default(),
            &Trade {
                side: TradeSide::Buy,
                quantity: d("10"),
                unit_price: d("10"),
                fees: d("2"),
                currency: usd(),
                fx_rate_to_reporting: d("1"),
            },
            &usd(),
        )
        .unwrap();
        let position = apply_trade(
            account_id(),
            asset_id(),
            &first_buy.position,
            &Trade {
                side: TradeSide::Buy,
                quantity: d("10"),
                unit_price: d("20"),
                fees: d("0"),
                currency: usd(),
                fx_rate_to_reporting: d("1"),
            },
            &usd(),
        )
        .unwrap()
        .position;

        let sale = apply_trade(
            account_id(),
            asset_id(),
            &position,
            &Trade {
                side: TradeSide::Sell,
                quantity: d("5"),
                unit_price: d("30"),
                fees: d("3"),
                currency: usd(),
                fx_rate_to_reporting: d("1"),
            },
            &usd(),
        )
        .unwrap();

        assert_eq!(sale.position.quantity, d("15"));
        assert_eq!(sale.position.cost_basis, d("226.50"));
        assert_eq!(sale.cash_change, d("147"));
        assert_eq!(sale.realized_pnl, d("71.50"));
        assert_eq!(
            sale.lines
                .iter()
                .map(|line| line.reporting_amount)
                .sum::<Decimal>(),
            d("0")
        );
    }

    #[test]
    fn sale_cannot_exceed_the_available_position() {
        let result = apply_trade(
            account_id(),
            asset_id(),
            &Position::default(),
            &Trade {
                side: TradeSide::Sell,
                quantity: d("1"),
                unit_price: d("10"),
                fees: d("0"),
                currency: usd(),
                fx_rate_to_reporting: d("1"),
            },
            &usd(),
        );

        assert!(result.is_err());
    }

    #[test]
    fn cash_movement_records_balanced_reporting_currency_lines() {
        let posting = apply_cash_movement(
            account_id(),
            &CashMovement {
                kind: CashMovementKind::Deposit,
                amount: d("100"),
                currency: Currency::new("EUR").unwrap(),
                fx_rate_to_reporting: d("1.08"),
            },
            &usd(),
        )
        .unwrap();

        assert_eq!(posting.cash_change, d("100"));
        assert_eq!(posting.reporting_cash_change, d("108.00"));
        assert_eq!(
            posting
                .lines
                .iter()
                .map(|line| line.reporting_amount)
                .sum::<Decimal>(),
            d("0")
        );
    }

    #[test]
    fn split_changes_quantity_and_preserves_cost_basis() {
        let position = Position {
            quantity: d("10"),
            cost_basis: d("250"),
        };
        let posting = apply_split(account_id(), asset_id(), &position, d("2"), &usd()).unwrap();

        assert_eq!(posting.position.quantity, d("20"));
        assert_eq!(posting.position.cost_basis, d("250"));
        assert_eq!(posting.lines[0].quantity_delta, d("10"));
        assert_eq!(
            posting
                .lines
                .iter()
                .map(|line| line.reporting_amount)
                .sum::<Decimal>(),
            d("0")
        );
    }

    #[test]
    fn transfer_carries_cost_basis_and_fx_difference_is_balanced() {
        let source = Position {
            quantity: d("10"),
            cost_basis: d("100"),
        };
        let destination = Position::default();
        let transfer = apply_transfer(
            account_id(),
            other_account_id(),
            asset_id(),
            &source,
            &destination,
            d("4"),
            &usd(),
        )
        .unwrap();

        assert_eq!(transfer.source_position.quantity, d("6"));
        assert_eq!(transfer.source_position.cost_basis, d("60.00"));
        assert_eq!(transfer.destination_position.quantity, d("4"));
        assert_eq!(transfer.destination_position.cost_basis, d("40.00"));
        assert_eq!(
            transfer
                .lines
                .iter()
                .map(|line| line.reporting_amount)
                .sum::<Decimal>(),
            d("0")
        );

        let cash = super::apply_currency_transfer(
            account_id(),
            d("100"),
            Currency::new("EUR").unwrap(),
            d("1.08"),
            other_account_id(),
            d("105"),
            usd(),
            d("1"),
            &super::Currency::new("USD").unwrap(),
        )
        .unwrap();
        assert_eq!(cash.realized_pnl, d("-3.00"));
        assert_eq!(
            cash.lines
                .iter()
                .map(|line| line.reporting_amount)
                .sum::<Decimal>(),
            d("0")
        );
    }

    #[test]
    fn reversing_a_journal_negates_each_original_line() {
        let posting = apply_cash_movement(
            account_id(),
            &CashMovement {
                kind: CashMovementKind::Withdrawal,
                amount: d("25"),
                currency: usd(),
                fx_rate_to_reporting: d("1"),
            },
            &usd(),
        )
        .unwrap();

        let reversed = reverse_journal(&posting.lines).unwrap();
        assert_eq!(reversed.len(), posting.lines.len());
        for (original, reversal) in posting.lines.iter().zip(reversed) {
            assert_eq!(original.amount, -reversal.amount);
            assert_eq!(original.reporting_amount, -reversal.reporting_amount);
            assert_eq!(original.quantity_delta, -reversal.quantity_delta);
        }
    }
}
