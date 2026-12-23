//! Whether the PC's own network cards are connected. This only reads their state; nothing is sent.

use windows_sys::Win32::NetworkManagement::IpHelper::{FreeMibTable, GetIfTable2, MIB_IF_TABLE2};
use windows_sys::Win32::NetworkManagement::Ndis::IfOperStatusUp;

/// Numbers of the real (not virtual) cards that have a connection right now.
pub fn connected() -> Vec<u32> {
    const HARDWARE: u8 = 1; // the first flag
    let mut t: *mut MIB_IF_TABLE2 = std::ptr::null_mut();
    unsafe {
        if GetIfTable2(&mut t) != 0 || t.is_null() {
            return vec![];
        }
        // Safety: Windows allocated NumEntries rows here, freed below.
        let rows = std::slice::from_raw_parts((*t).Table.as_ptr(), (*t).NumEntries as usize);
        let up = rows.iter().filter(|r| r.InterfaceAndOperStatusFlags._bitfield & HARDWARE != 0 && r.OperStatus == IfOperStatusUp);
        let up = up.map(|r| r.InterfaceIndex).collect();
        FreeMibTable(t.cast());
        up
    }
}
