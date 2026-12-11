# Vestora Financial Records

This glossary defines the financial records used by Vestora so that the UI, API, and ledger use the same terms.

## Portfolio and custody

**Portfolio**:
A user-owned collection of investment and cash activity with one reporting currency.
_Avoid_: Account (for the whole portfolio)

**Account**:
A custody or cash account inside a portfolio. An account may hold cash in more than one currency and assets in more than one instrument.
_Avoid_: Portfolio

**Asset**:
A financial instrument whose position is tracked by quantity, such as a stock, fund, bond, or other investment.
_Avoid_: Holding (when referring to the instrument itself)

## Activity and value

**Transaction**:
An immutable business event such as a buy, sell, cash movement, transfer, split, or reversal.
_Avoid_: Editable position

**Ledger line**:
One signed effect of a posted transaction on cash, an asset's carrying value, capital, or profit and loss.
_Avoid_: Transaction (a transaction may have several ledger lines)

**Position**:
The quantity and weighted-average cost basis for one asset in one custody account, derived from posted transactions.
_Avoid_: Manually entered holding

**Cost basis**:
The remaining acquisition cost of a position in the portfolio reporting currency. Buy fees increase it; selling removes a weighted share of it.
_Avoid_: Market value

**Reporting amount**:
An amount converted to the portfolio's reporting currency using the FX rate recorded with the activity.
_Avoid_: Execution amount (the amount actually exchanged in the source currency)
