//! Inter-core FIFO.
//!
//! The SIO contains two physical FIFOs, each 32 bits wide and 8 words deep:
//!
//! - FIFO 0→1 — written by Core 0, read by Core 1
//! - FIFO 1→0 — written by Core 1, read by Core 0
//!
//! Each core sees one FIFO as its TX (outgoing) and the other as its RX
//! (incoming). The hardware routes `FIFO_WR` / `FIFO_RD` to the correct
//! physical FIFO, so these functions behave identically on both cores.
//!
//! The interrupt is the logical OR of the VLD, ROE and WOF bits in `FIFO_ST`.
//! Reading the RX FIFO clears VLD; writing any value to `FIFO_ST` clears both
//! sticky error flags (they cannot be cleared independently).
//!
//! ```ignore
//! use rp2350::multicore::fifo;
//!
//! // Core 0:
//! fifo::write(0x12345678);
//!
//! // Core 1:
//! let value = fifo::read();
//! ```

use crate::sio::sio;

/// Check if the RX FIFO has data available.
#[inline]
pub fn is_read_ready() -> bool {
    sio().fifo_st.vld()
}

/// Check if the TX FIFO has space for writing.
#[inline]
pub fn is_write_ready() -> bool {
    sio().fifo_st.rdy()
}

/// Check if the RX FIFO was read when empty (sticky error).
#[inline]
pub fn read_error() -> bool {
    sio().fifo_st.roe()
}

/// Check if the TX FIFO was written when full (sticky error).
#[inline]
pub fn write_error() -> bool {
    sio().fifo_st.wof()
}

/// Clear both sticky error flags (ROE and WOF).
///
/// Writing any value to `FIFO_ST` clears both flags at once.
#[inline]
pub fn clear_errors() {
    sio().fifo_st.write_bits(0);
}

/// Try to write a value to the FIFO (non-blocking).
///
/// Returns `Ok(())` on success, or `Err(value)` if the FIFO was full.
#[inline]
pub fn try_write(value: u32) -> Result<(), u32> {
    if is_write_ready() {
        sio().fifo_wr.write_bits(value);
        // Make the write visible to the other core.
        rp2350_rt::asm::sev();
        Ok(())
    } else {
        Err(value)
    }
}

/// Try to read a value from the FIFO (non-blocking).
///
/// Returns `Some(value)` if data was available, or `None` if the FIFO was empty.
#[inline]
pub fn try_read() -> Option<u32> {
    if is_read_ready() {
        let value = sio().fifo_rd.read_bits();
        // Reading frees a slot — wake a writer blocked in `write()`.
        rp2350_rt::asm::sev();
        Some(value)
    } else {
        None
    }
}

/// Write a value to the FIFO (blocking).
#[inline]
pub fn write(value: u32) {
    while !is_write_ready() {
        rp2350_rt::asm::wfe();
    }
    sio().fifo_wr.write_bits(value);
    rp2350_rt::asm::sev();
}

/// Read a value from the FIFO (blocking).
#[inline]
pub fn read() -> u32 {
    while !is_read_ready() {
        rp2350_rt::asm::wfe();
    }
    let value = sio().fifo_rd.read_bits();
    // Reading frees a slot — wake a writer blocked in `write()`.
    rp2350_rt::asm::sev();
    value
}

/// Drain the RX FIFO, discarding all values.
#[inline]
pub fn drain() {
    while is_read_ready() {
        let _ = sio().fifo_rd.read_bits();
    }
    // Draining frees slots — wake a writer blocked in `write()`.
    rp2350_rt::asm::sev();
}
