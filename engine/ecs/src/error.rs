//! Errors of the ECS: values, never panics (digest section 4).

use core::fmt;

/// Why an ECS operation was refused. Every variant except [`EcsError::StorageMismatch`] leaves the
/// world as it was; `StorageMismatch` reports an internal inconsistency that no caller can cause,
/// and the world should be dropped after it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EcsError {
    /// The entity was despawned (or never existed): its generation no longer matches its slot.
    StaleEntity,
    /// The entity does not have the component that was asked to be removed.
    MissingComponent,
    /// More entities than a 32-bit slot index can name.
    TooManyEntities,
    /// More component types, or archetypes, than a 32-bit index can name.
    TooManyComponents,
    /// The allocator could not give the room a reserve asked for (or the size cannot be named).
    /// The world is as it was, apart from capacity that was already reserved.
    OutOfMemory,
    /// A column did not hold the type its component id says, or a row was out of range: an internal inconsistency, reported
    /// instead of panicking.
    StorageMismatch,
    /// A query names a component twice, or reads and writes the same component: its declared
    /// access conflicts with itself.
    ConflictingAccess,
    /// The scheduler refused a parallel call (a zero grain refuses before anything runs; a refusal
    /// later leaves the entities of the tables and chunks that already ran changed).
    Jobs(jobs::error::JobError),
}

impl fmt::Display for EcsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let text = match self {
            Self::StaleEntity => "the entity was despawned",
            Self::MissingComponent => "the entity does not have that component",
            Self::TooManyEntities => "too many entities for a 32-bit slot index",
            Self::TooManyComponents => "too many component types or archetypes",
            Self::OutOfMemory => "the storage could not reserve the room asked for",
            Self::StorageMismatch => "the storage is inconsistent (wrong column type or row)",
            Self::ConflictingAccess => "the query names a component twice or reads and writes it",
            Self::Jobs(_) => "the scheduler refused the parallel call",
        };
        f.write_str(text)
    }
}

impl std::error::Error for EcsError {}

#[cfg(test)]
mod tests {
    use super::EcsError;

    #[test]
    fn every_error_has_its_own_message() {
        let all = [
            EcsError::StaleEntity,
            EcsError::MissingComponent,
            EcsError::TooManyEntities,
            EcsError::TooManyComponents,
            EcsError::OutOfMemory,
            EcsError::StorageMismatch,
            EcsError::ConflictingAccess,
            EcsError::Jobs(jobs::error::JobError::InvalidGrain),
        ];
        let texts: Vec<String> = all.iter().map(ToString::to_string).collect();
        assert!(texts.iter().all(|t| !t.is_empty()));
        let mut sorted = texts;
        sorted.sort();
        sorted.dedup();
        assert_eq!(sorted.len(), all.len());
    }
}
