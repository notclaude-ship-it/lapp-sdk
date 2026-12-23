//! Émetteur infrarouge. Permission `ir` dans le manifeste.
//!
//! Un motif (`pattern`) est une suite de durées en microsecondes, comme `ConsumerIrManager` sous Android :
//! émission, silence, émission, silence...
//!
//! ```no_run
//! use lapp_sdk::ir;
//! if ir::available() {
//!     ir::send_nec(0x04, 0x08).unwrap();                    // télécommande NEC : adresse, commande
//!     ir::transmit(38_000, &[9000, 4500, 560, 560, 560]).unwrap(); // motif libre
//! }
//! ```
//! Deux pilotes : `/dev/lirc0` (Linux standard) sinon `/dev/spidev0.1` (téléphones `ir-spi`, ex. Redmi Note 12).
//! `transmit` bloque le temps de l'émission.
use std::ffi::{c_int, c_ulong};
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::os::fd::AsRawFd;

const LIRC: &str = "/dev/lirc0";
const SPI: &str = "/dev/spidev0.1";
const LIRC_SET_SEND_CARRIER: c_ulong = 0x4004_6913;
const SPI_IOC_WR_MAX_SPEED_HZ: c_ulong = 0x4004_6b04;
/// 19,2 MHz / 20 : fréquence réellement produite par le contrôleur (demander 1 MHz donne aussi 960 kHz).
const SPI_HZ: u32 = 960_000;

extern "C" {
    fn ioctl(fd: c_int, request: c_ulong, ...) -> c_int;
}

fn set(f: &fs::File, request: c_ulong, value: u32) -> io::Result<()> {
    // SAFETY : ces deux ioctl lisent un u32 valide pendant tout l'appel.
    if unsafe { ioctl(f.as_raw_fd(), request, &value as *const u32) } < 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

fn spi_is_ir() -> bool {
    fs::read("/sys/class/spidev/spidev0.1/device/of_node/compatible")
        .map(|c| c.windows(6).any(|w| w == b"ir-spi"))
        .unwrap_or(false)
}

/// Vrai si un émetteur infrarouge est accessible.
pub fn available() -> bool {
    fs::metadata(LIRC).is_ok() || (fs::metadata(SPI).is_ok() && spi_is_ir())
}

/// Porteuse échantillonnée au rythme du bus SPI (rapport cyclique 50 %).
fn spi_bits(carrier_hz: u32, pattern: &[u32]) -> Vec<u8> {
    let hz = SPI_HZ as u64;
    // numéro du bit correspondant à un instant en µs
    let bit = |us: u64| (us * hz / 1_000_000) as usize;
    let total: u64 = pattern.iter().map(|&d| d as u64).sum();
    let mut out = vec![0u8; bit(total) / 8 + 2];
    let mut t = 0u64;
    for (i, &d) in pattern.iter().enumerate() {
        if i % 2 == 0 {
            let first = bit(t);
            for b in first..bit(t + d as u64) {
                if ((b - first) as u64 * carrier_hz as u64) % hz < hz / 2 {
                    out[b / 8] |= 0x80 >> (b % 8);
                }
            }
        }
        t += d as u64;
    }
    out
}

/// Émet `pattern` (µs) avec une porteuse de `carrier_hz` (20 à 60 kHz, 280 ms au maximum).
pub fn transmit(carrier_hz: u32, pattern: &[u32]) -> io::Result<()> {
    let total: u64 = pattern.iter().map(|&d| d as u64).sum();
    if !(20_000..=60_000).contains(&carrier_hz) || pattern.is_empty() || total > 279_000 {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "porteuse ou motif hors limites"));
    }
    if fs::metadata(LIRC).is_ok() {
        let mut f = OpenOptions::new().write(true).open(LIRC)?;
        set(&f, LIRC_SET_SEND_CARRIER, carrier_hz)?;
        // LIRC veut un nombre impair de durées (finit par une émission)
        let n = if pattern.len() % 2 == 0 { pattern.len() - 1 } else { pattern.len() };
        let raw: Vec<u8> = pattern[..n].iter().flat_map(|d| d.to_ne_bytes()).collect();
        return f.write_all(&raw);
    }
    if !spi_is_ir() {
        return Err(io::Error::new(io::ErrorKind::NotFound, "pas d'émetteur infrarouge"));
    }
    let mut f = OpenOptions::new().write(true).open(SPI)?;
    set(&f, SPI_IOC_WR_MAX_SPEED_HZ, SPI_HZ)?;
    let bits = spi_bits(carrier_hz, pattern);
    // un seul write : le transfert doit être continu
    if f.write(&bits)? != bits.len() {
        return Err(io::Error::new(io::ErrorKind::WriteZero, "écriture SPI incomplète"));
    }
    Ok(())
}

/// Motif NEC (38 kHz). Une adresse au-delà de 0xFF est envoyée en NEC étendu.
pub fn nec(address: u16, command: u8) -> Vec<u32> {
    let low = address as u8;
    let high = if address > 0xFF { (address >> 8) as u8 } else { !low };
    let mut p = vec![9000, 4500];
    for byte in [low, high, command, !command] {
        for bit in 0..8 {
            p.push(560);
            p.push(if byte >> bit & 1 == 1 { 1690 } else { 560 });
        }
    }
    p.push(560);
    p
}

/// Envoie une commande NEC.
pub fn send_nec(address: u16, command: u8) -> io::Result<()> {
    transmit(38_000, &nec(address, command))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bits_de_porteuse_et_silence() {
        let b = spi_bits(38_000, &[1000, 1000]);
        let ones: u32 = b[..120].iter().map(|x| x.count_ones()).sum();
        assert!((470..=490).contains(&ones));
        assert!(b[120..].iter().all(|&x| x == 0));
    }

    #[test]
    fn trame_nec() {
        assert_eq!(nec(0x04, 0x08).len(), 67);
    }
}
