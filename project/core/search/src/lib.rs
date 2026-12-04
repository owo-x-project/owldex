//! 検索。文書モデルとコードからの参照から、メモリの上の索引で正本を探す。

mod index;
mod normalize;
mod query;

pub use index::{
    Hit, Index, Match, References, RequirementEntry, SpecLocation, Unit, search_worktrees,
};
pub use normalize::{Normalized, fold, normalize};
pub use query::{Condition, Query, QueryError, Term, UnitKind};
