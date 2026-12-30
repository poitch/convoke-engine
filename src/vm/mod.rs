//! Runs the parsed Java. A running game is only data (stack, frames, heap), so it can stop at any
//! question a player must answer and be copied or resumed later.
pub mod compile;
pub mod db;
pub mod fast;
pub mod jdk;
pub mod ours;
pub mod program;
pub mod run;
pub mod value;
pub mod weigh;
pub mod words;
pub mod host;
