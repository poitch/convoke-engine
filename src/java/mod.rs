//! Reads Java source: just the language XMage is written in (Java 8, annotations kept only on classes and methods).
pub mod ast;
pub mod lex;
pub mod parse;
pub mod sym;
pub mod walk;
