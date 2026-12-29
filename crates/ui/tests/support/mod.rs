//! What several off-screen tests of this crate share (`CLAUDE.md` › Implementation rules: test helpers have one home):
//! the Table's test window (`table`), the Kit (`kit`), the main window over fake drives (`scan`), small scanned trees
//! (`tree`), a fake of the file actions (`file_ops`), the gate their fake workers wait at (`gate`), a fake of the shell and
//! the clipboard (`shell`) and one of the browser (`browser`).

pub mod browser;
pub mod file_ops;
pub mod gate;
pub mod kit;
pub mod scan;
pub mod shell;
pub mod table;
pub mod tree;
