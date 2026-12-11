use serde::Serialize;
use sqlx::FromRow;
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct Portfolio {
    pub id: Uuid,
    pub name: String,
    pub reporting_currency: String,
}
