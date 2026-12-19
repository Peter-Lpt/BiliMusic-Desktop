#![allow(dead_code, unused_imports, unexpected_cfgs)]
mod domain {
    pub mod loudness;
    pub mod source_title;
}
#[path = "provider/bilibili.rs"]
pub mod bili;
