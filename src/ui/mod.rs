//! The window. Drawn by PureFrame itself into plain memory, so it never uses the graphics card, and everything it
//! needs exists only while it's open.

pub mod access;
pub mod canvas;
pub mod settings;
pub mod view;

/// Colors, as 0xRRGGBB. Cyan always means "your game gets this back".
pub mod color {
    pub const BG: u32 = 0x0A0D14;
    pub const SIDE: u32 = 0x0E121B;
    pub const PANEL: u32 = 0x121724;
    pub const RAISED: u32 = 0x1B2234;
    pub const HOVER: u32 = 0x242D44;
    pub const LINE: u32 = 0x20283A;
    pub const TEXT: u32 = 0xE9EDF6;
    pub const MUTED: u32 = 0x949EB4;
    pub const STAYS: u32 = 0x4A5672;
    pub const CYAN: u32 = 0x2CD4EF;
    pub const VIOLET: u32 = 0x9A7BFF;
    pub const AMBER: u32 = 0xF2B84B;
    pub const RED: u32 = 0xF58080;
    pub const GREEN: u32 = 0x4ADE9C;
}
