pub mod corpus;
pub mod ngram;
pub mod bitset;
pub mod idf;
pub mod matrix;
pub mod eval;
pub mod scorer;
pub mod sparse;
pub mod positional;
pub mod bloom;

pub use corpus::load_corpus;
pub use ngram::{ngrams, gram_set};
pub use bitset::DocBits;
pub use idf::Vocab;
pub use matrix::{
    build_mdoc_binary, build_mdoc_idf, build_mdoc_idf_masked,
    build_mdoc_shift, build_mdoc_shift_idf,
    row_normalize, ppr, hop,
};
pub use eval::{gini, top_k, shorten, reach_count, row_sum_stats};
pub use positional::{gram_positions, positional_sim, union_idf_for_doc};
