use std::fmt;

#[derive(Debug)]
pub enum BotError {
    Config(String),
    Database(String),
    Permission(String),
    Validation(String),
    Internal(String),
}

impl BotError {
    pub fn user_message(&self) -> String {
        match self {
            BotError::Config(_) => "La configuración del bot no está lista todavía.".to_string(),
            BotError::Database(_) => "Hubo un problema al consultar la base de datos. Intenta de nuevo.".to_string(),
            BotError::Permission(msg) => format!("No se puede completar la acción: {msg}"),
            BotError::Validation(msg) => format!("Dato inválido: {msg}"),
            BotError::Internal(_) => "Ocurrió un error inesperado al ejecutar la acción.".to_string(),
        }
    }
}

impl fmt::Display for BotError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            BotError::Config(msg) => write!(f, "ConfigError: {msg}"),
            BotError::Database(msg) => write!(f, "DatabaseError: {msg}"),
            BotError::Permission(msg) => write!(f, "PermissionError: {msg}"),
            BotError::Validation(msg) => write!(f, "ValidationError: {msg}"),
            BotError::Internal(msg) => write!(f, "InternalError: {msg}"),
        }
    }
}

impl std::error::Error for BotError {}
