use crate::{Result, SourceOperation, UnexpectedError};

pub fn random_hex(bytes: usize) -> Result<String> {
    let mut buffer = vec![0u8; bytes];
    getrandom::fill(&mut buffer).map_err(|source| UnexpectedError::Source {
        operation: SourceOperation::Random,
        source: Box::new(source),
    })?;
    Ok(buffer.iter().map(|byte| format!("{byte:02x}")).collect())
}
