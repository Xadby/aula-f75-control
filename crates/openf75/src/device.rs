//! HID transport and device operations (plan Step 3).
//!
//! Only the primitives `read`/`send` and the `cable_*`/`dongle_*` helpers touch HID.
//! Public write methods call `writable()` once; composites call it once and use the `put_*` helpers.

#[cfg(windows)]
use std::os::windows::process::CommandExt;
#[cfg(windows)]
use std::process::Command;
use std::thread::sleep;
use std::time::{Duration, Instant};

#[cfg(windows)]
use anyhow::Context;
use anyhow::{bail, ensure, Result};
use hidapi::{DeviceInfo, HidApi, HidDevice};
use serde::{Deserialize, Serialize};

use crate::layout::EFFECTS;
use crate::macros::Macro;
use crate::proto::{
    self, Cmd, LedBlock, PaletteTable, PerKey, CABLE_VIDPID, DONGLE_VIDPID, KNOWN_PSD,
};
use crate::storage;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;
/// Effect row of self-define (per-key) mode, 0-based.
pub const SELF_DEFINE_ROW: usize = 18;

fn pause(ms: u64) {
    sleep(Duration::from_millis(ms));
}

pub enum Transport {
    Cable(HidDevice),
    Dongle(HidDevice),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Cable,
    Dongle,
}

pub struct Device {
    t: Transport,
    pub kind: Kind,
    pub psd: Option<[u8; 6]>,
    pub fw: u16,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Colour {
    /// Palette slot 0..=6.
    Slot(u8),
    Custom([u8; 3]),
    Random,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Snapshot {
    pub led: Vec<u8>,
    pub table: Vec<u8>,
    pub perkey: Vec<u8>,
    pub layers: [Vec<u8>; 2],
    pub macros: Vec<Macro>,
}

fn find<'a>(api: &'a HidApi, vidpid: (u16, u16), page: u16, usage: u16) -> Option<&'a DeviceInfo> {
    api.device_list().find(|i| {
        (i.vendor_id(), i.product_id()) == vidpid && i.usage_page() == page && i.usage() == usage
    })
}

/// Opens a HID device; on Linux a permission failure tells the user which udev rule to install.
fn open_device(i: &DeviceInfo, api: &HidApi) -> Result<HidDevice> {
    i.open_device(api).map_err(|e| open_error(i, e))
}

#[cfg(target_os = "linux")]
fn open_error(i: &DeviceInfo, e: hidapi::HidError) -> anyhow::Error {
    use std::os::unix::ffi::OsStrExt;
    let path = std::ffi::OsStr::from_bytes(i.path().to_bytes());
    // hidapi's error does not say why the open failed, so probe the node to tell permission apart.
    match std::fs::OpenOptions::new().read(true).write(true).open(path) {
        Err(io) if io.kind() == std::io::ErrorKind::PermissionDenied => anyhow::anyhow!(
            "sem permissão para abrir o teclado em {}. Instale a regra udev packaging/linux/70-openf75.rules em /usr/lib/udev/rules.d/70-openf75.rules, recarregue com `sudo udevadm control --reload && sudo udevadm trigger` e reconecte o teclado",
            path.display()
        ),
        _ => e.into(),
    }
}

#[cfg(not(target_os = "linux"))]
fn open_error(_: &DeviceInfo, e: hidapi::HidError) -> anyhow::Error {
    e.into()
}

pub fn open() -> Result<Device> {
    let api = HidApi::new()?;
    let (kind, t, fw) = if let Some(i) = find(&api, CABLE_VIDPID, 0xFF00, 1) {
        (
            Kind::Cable,
            Transport::Cable(open_device(i, &api)?),
            i.release_number(),
        )
    } else if let Some(i) = find(&api, DONGLE_VIDPID, 0xFF02, 2) {
        (
            Kind::Dongle,
            Transport::Dongle(open_device(i, &api)?),
            i.release_number(),
        )
    } else {
        bail!("AULA F75 não encontrado por USB-C ou receptor 2.4G. Bluetooth não é suportado.");
    };
    let mut dev = Device {
        t,
        kind,
        psd: None,
        fw,
    };
    if let Transport::Cable(h) = &dev.t {
        dev.psd = cable_read(h, 0x82, 1, 6)
            .ok()
            .and_then(|v| v.try_into().ok());
    }
    Ok(dev)
}

fn hex(b: &[u8]) -> String {
    b.iter()
        .map(|x| format!("{x:02x}"))
        .collect::<Vec<_>>()
        .join(" ")
}

/// OemDrv.exe is Windows-only; elsewhere it is never running.
#[cfg(windows)]
pub fn oem_running() -> Result<bool> {
    let output = Command::new("tasklist")
        .args(["/FI", "IMAGENAME eq OemDrv.exe", "/NH"])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .context("não foi possível verificar se o software da AULA está aberto")?;
    ensure!(
        output.status.success(),
        "tasklist falhou ao verificar o software da AULA"
    );
    Ok(String::from_utf8_lossy(&output.stdout).contains("OemDrv.exe"))
}

#[cfg(not(windows))]
pub fn oem_running() -> Result<bool> {
    Ok(false)
}

fn ensure_oem_not_running(oem: Result<bool>) -> Result<()> {
    if oem? {
        bail!("Feche o software da AULA (OemDrv.exe) antes de gravar");
    }
    Ok(())
}

fn fixed<const N: usize>(v: &[u8], what: &str) -> Result<[u8; N]> {
    v.try_into()
        .map_err(|_| anyhow::anyhow!("snapshot inválido: {what}"))
}

fn validate_layer(data: &[u8; 512], n: u8) -> Result<()> {
    if data.iter().all(|&b| b == 0) || data.iter().all(|&b| b == 0xFF) {
        bail!("camada {n} vazia ou inválida");
    }
    Ok(())
}

fn verify_readback(expected: &[u8], actual: &[u8], what: &str) -> Result<()> {
    ensure!(
        expected == actual,
        "leitura após gravação divergente: {what}"
    );
    Ok(())
}

fn ensure_knob_supported(kind: Kind) -> Result<()> {
    ensure!(
        kind == Kind::Dongle,
        "configuração da rodinha não foi validada no cabo; use o receptor 2.4G"
    );
    Ok(())
}

fn ensure_palette_supported(kind: Kind) -> Result<()> {
    ensure!(
        kind == Kind::Cable,
        "paleta RGB não é suportada no receptor 2.4G"
    );
    Ok(())
}

struct RestoreData {
    led: LedBlock,
    table: Option<PaletteTable>,
    perkey: PerKey,
    layers: [[u8; 512]; 2],
    macros: Option<Vec<u8>>,
}

fn prepare_restore(s: &Snapshot) -> Result<RestoreData> {
    let led = LedBlock(fixed(&s.led, "LED")?);
    led.validate()?;
    let table = if s.table.is_empty() {
        None
    } else {
        let table = PaletteTable(fixed(&s.table, "paleta")?);
        table.validate()?;
        Some(table)
    };
    let perkey = PerKey(fixed(&s.perkey, "por tecla")?);
    let layers = [
        fixed(&s.layers[0], "camada 0")?,
        fixed(&s.layers[1], "camada 1")?,
    ];
    validate_layer(&layers[0], 0)?;
    validate_layer(&layers[1], 1)?;
    let macros = if s.macros.is_empty() {
        None
    } else {
        Some(crate::macros::encode_buffer(&s.macros)?)
    };
    Ok(RestoreData {
        led,
        table,
        perkey,
        layers,
        macros,
    })
}

impl Device {
    pub fn writable_with(&self, oem: Result<bool>, online: bool) -> Result<()> {
        if self.kind == Kind::Cable {
            match self.psd {
                Some(p) if KNOWN_PSD.contains(&p) => {}
                other => bail!(
                    "modelo não suportado: psd={}",
                    other.map_or("desconhecido".to_string(), |p| hex(&p))
                ),
            }
        }
        ensure_oem_not_running(oem)?;
        if self.kind == Kind::Dongle && !online {
            bail!("Teclado dormindo ou desligado: pressione uma tecla");
        }
        Ok(())
    }

    pub fn writable(&self) -> Result<()> {
        self.writable_with(oem_running(), self.kind == Kind::Cable || self.online()?)
    }

    pub fn online(&self) -> Result<bool> {
        match &self.t {
            Transport::Cable(_) => Ok(true),
            Transport::Dongle(h) => {
                Ok(dongle_read(h, 0x07, 0, 1)?.first().is_some_and(|&b| b != 0))
            }
        }
    }

    pub fn led(&self) -> Result<LedBlock> {
        for attempt in 0..5 {
            if attempt > 0 {
                pause(100);
            }
            if let Ok(v) = self.read(Cmd::Led, 0, 128) {
                if let Ok(arr) = <[u8; 128]>::try_from(v.as_slice()) {
                    let b = LedBlock(arr);
                    if b.validate().is_ok() {
                        return Ok(b);
                    }
                }
            }
        }
        bail!("bloco LED inválido (sem 5A A5)")
    }

    pub fn set_led(&self, b: &LedBlock) -> Result<()> {
        self.writable()?;
        self.put_led(b)?;
        let actual = self.led()?;
        verify_readback(&b.0, &actual.0, "bloco LED")
    }

    /// The device palette, or `None` when it cannot be read (the receiver never answers 0x49).
    pub fn table_read(&self) -> Option<PaletteTable> {
        if matches!(self.t, Transport::Dongle(_)) {
            return None; // the receiver never answers 0x49 (observed); don't spend 3 s per attempt
        }
        let v = self.read(Cmd::Table, 0, 512).ok()?;
        let a = <[u8; 512]>::try_from(v.as_slice()).ok()?;
        (a[506] == 0x5A && a[507] == 0xA5).then_some(PaletteTable(a))
    }

    /// Display only: falls back to defaults. Never feed this to a write or a backup.
    pub fn table(&self) -> Result<PaletteTable> {
        Ok(self.table_read().unwrap_or_else(PaletteTable::defaults))
    }

    pub fn set_table(&self, t: &PaletteTable) -> Result<()> {
        ensure_palette_supported(self.kind)?;
        t.validate()?;
        self.writable()?;
        self.put_table(t)?;
        let actual = self
            .table_read()
            .ok_or_else(|| anyhow::anyhow!("não foi possível ler a paleta após gravá-la"))?;
        verify_readback(&t.0, &actual.0, "paleta RGB")
    }

    pub fn layer(&self, n: u8) -> Result<[u8; 512]> {
        ensure!(n <= 1, "camada inválida: {n}");
        let a: [u8; 512] = self
            .read(Cmd::Matrix, n, 512)?
            .try_into()
            .map_err(|_| anyhow::anyhow!("camada {n}: tamanho inválido"))?;
        validate_layer(&a, n)?;
        Ok(a)
    }

    /// Writes a layer; slot 127 (wheel knob) keeps the value currently on the device.
    pub fn set_layer(&self, n: u8, data: &[u8; 512]) -> Result<()> {
        self.writable()?;
        let cur = self.layer(n)?;
        let mut d = *data;
        d[508..512].copy_from_slice(&cur[508..512]);
        self.put_layer(n, &d)?;
        let actual = self.layer(n)?;
        verify_readback(&d, &actual, "mapa de teclas")
    }

    pub fn perkey(&self) -> Result<PerKey> {
        let v = self.read(Cmd::PerKey, 0, 384)?;
        Ok(PerKey(fixed(&v, "por tecla")?))
    }

    pub fn set_perkey(&self, p: &PerKey) -> Result<()> {
        self.writable()?;
        self.put_perkey(p)?;
        let actual = self.perkey()?;
        verify_readback(&p.0, &actual.0, "cores por tecla")
    }

    /// Writes the raw macro buffer. Receiver: 512-byte pages with sub = page.
    /// The device has no supported macro read-back command.
    pub fn set_macros(&self, buf: &[u8]) -> Result<()> {
        self.writable()?;
        self.put_macros(buf)
    }

    /// Shortcut: skips `writable()` because the audio stream sends ~30 frames/s and
    /// `writable()` spawns tasklist; `audio::start` checks once before streaming.
    pub fn realtime(&self, frame: &[u8; 378]) -> Result<()> {
        self.send(Cmd::Realtime, 0, frame)
    }

    pub fn factory_reset(&self) -> Result<()> {
        self.writable()?;
        self.send(Cmd::Reset, 0, &[0])
    }

    pub fn set_knob_volume(&self, volume: bool) -> Result<()> {
        ensure_knob_supported(self.kind)?;
        self.writable()?;
        let mut led = self.led()?;
        led.set_knob_volume(volume);
        self.put_led(&led)?;
        let actual = self.led()?;
        verify_readback(&led.0, &actual.0, "função da rodinha")
    }

    pub fn apply_effect(
        &self,
        row: usize,
        brightness: u8,
        speed: u8,
        colour: Colour,
    ) -> Result<()> {
        self.writable()?;
        ensure!(row < EFFECTS.len(), "efeito inválido: {row}");
        ensure!(brightness <= 9, "brilho deve ser 0..9");
        ensure!(speed <= 4, "velocidade deve ser 0..4");
        let mut led = self.led()?;
        let mut table = None;
        let nibble = match colour {
            Colour::Slot(s) => {
                ensure!(s <= 6, "cor deve ser 0..6");
                s
            }
            Colour::Random => 7,
            Colour::Custom(rgb) => {
                let mut t = self.table_read().ok_or_else(|| {
                    anyhow::anyhow!("cor personalizada exige ler a paleta, e este teclado não a devolve (use o cabo ou um slot 0-6)")
                })?;
                let cur = led.slot(row).map_or(7, |s| s.2);
                let slot = if cur == 7 { 0 } else { cur };
                t.set(row, slot as usize, rgb)?;
                table = Some(t);
                slot
            }
        };
        led.set_effect(row, brightness, speed, nibble)?;
        self.put_led(&led)?;
        let actual_led = self.led()?;
        verify_readback(&led.0, &actual_led.0, "efeito de iluminação")?;
        if let (Some(t), true) = (&table, row != SELF_DEFINE_ROW) {
            self.put_table(t)?;
            let actual_table = self
                .table_read()
                .ok_or_else(|| anyhow::anyhow!("não foi possível ler a paleta após gravá-la"))?;
            verify_readback(&t.0, &actual_table.0, "cor personalizada")?;
        }
        Ok(())
    }

    pub fn apply_perkey(&self, p: &PerKey) -> Result<()> {
        self.writable()?;
        let mut led = self.led()?;
        let (b, s, n) = led.slot(SELF_DEFINE_ROW).unwrap_or((0, 0, 0));
        led.set_effect(SELF_DEFINE_ROW, b, s, n)?;
        self.put_led(&led)?;
        self.put_perkey(p)?;
        let actual_led = self.led()?;
        verify_readback(&led.0, &actual_led.0, "modo por tecla")?;
        let actual_perkey = self.perkey()?;
        verify_readback(&p.0, &actual_perkey.0, "cores por tecla")
    }

    pub fn snapshot(&self) -> Result<Snapshot> {
        Ok(Snapshot {
            led: self.led()?.0.to_vec(),
            table: self.table_read().map(|t| t.0.to_vec()).unwrap_or_default(),
            perkey: self.perkey()?.0.to_vec(),
            layers: [self.layer(0)?.to_vec(), self.layer(1)?.to_vec()],
            macros: storage::load_macros()?,
        })
    }

    pub fn restore(&self, s: &Snapshot) -> Result<()> {
        let restore = prepare_restore(s)?;
        self.writable()?;
        self.put_layer(0, &restore.layers[0])?;
        self.put_layer(1, &restore.layers[1])?;
        if let Some(macros) = &restore.macros {
            self.put_macros(macros)?;
            storage::write_macros_file(&s.macros)?;
        }
        // Observed on the receiver: per-key data is only kept when written while self-define is selected.
        let mut tmp = restore.led.clone();
        let (b, sp, n) = tmp.slot(SELF_DEFINE_ROW).unwrap_or((0, 0, 0));
        tmp.set_effect(SELF_DEFINE_ROW, b, sp, n)?;
        self.put_led(&tmp)?;
        self.put_perkey(&restore.perkey)?;
        self.put_led(&restore.led)?;
        if let Some(table) = &restore.table {
            if matches!(&self.t, Transport::Cable(_)) {
                self.put_table(table)?;
                let actual = self.table_read().ok_or_else(|| {
                    anyhow::anyhow!("não foi possível ler a paleta após restaurá-la")
                })?;
                verify_readback(&table.0, &actual.0, "paleta restaurada")?;
            }
        }
        verify_readback(
            &restore.layers[0],
            &self.layer(0)?,
            "camada base restaurada",
        )?;
        verify_readback(&restore.layers[1], &self.layer(1)?, "camada Fn restaurada")?;
        let actual_perkey = self.perkey()?;
        verify_readback(
            &restore.perkey.0,
            &actual_perkey.0,
            "cores por tecla restauradas",
        )?;
        let actual_led = self.led()?;
        verify_readback(&restore.led.0, &actual_led.0, "bloco LED restaurado")?;
        Ok(())
    }

    // ---- unchecked writers: callers must have called writable() ----

    fn put_led(&self, b: &LedBlock) -> Result<()> {
        b.validate()?;
        pause(60);
        self.send(Cmd::Led, 0, &b.0)
    }

    fn put_table(&self, t: &PaletteTable) -> Result<()> {
        pause(130);
        self.send(Cmd::Table, 0, &t.0)
    }

    fn put_layer(&self, n: u8, d: &[u8; 512]) -> Result<()> {
        self.send(Cmd::Matrix, n, d)?;
        pause(50);
        Ok(())
    }

    fn put_perkey(&self, p: &PerKey) -> Result<()> {
        pause(100);
        self.send(Cmd::PerKey, 0, &p.0)
    }

    fn put_macros(&self, buf: &[u8]) -> Result<()> {
        match &self.t {
            Transport::Cable(_) => self.send(Cmd::Macro, 0, buf),
            Transport::Dongle(_) => {
                for (page, chunk) in buf.chunks(512).enumerate() {
                    if page > 0 {
                        pause(100);
                    }
                    self.send(Cmd::Macro, page as u8, chunk)?;
                }
                Ok(())
            }
        }
    }

    // ---- primitives ----

    fn read(&self, cmd: Cmd, sub: u8, len: usize) -> Result<Vec<u8>> {
        match &self.t {
            Transport::Cable(h) => cable_read(h, cmd.cable() | 0x80, sub, len),
            Transport::Dongle(h) => dongle_read(h, cmd.dongle() | 0x40, sub, len),
        }
    }

    fn send(&self, cmd: Cmd, sub: u8, data: &[u8]) -> Result<()> {
        let rt = matches!(cmd, Cmd::Realtime);
        match &self.t {
            Transport::Cable(h) => cable_write(h, cmd.cable(), sub, data, if rt { 7 } else { 20 }),
            Transport::Dongle(h) => {
                dongle_write(h, cmd.dongle(), sub, data, if rt { 10 } else { 15 })
            }
        }
    }
}

// ---- cable: 520-byte feature reports, report id 0x06 ----

fn cable_write(h: &HidDevice, cmd: u8, sub: u8, data: &[u8], delay: u64) -> Result<()> {
    for frame in proto::cable_frames(cmd, sub, data) {
        pause(delay);
        let mut attempt = 1;
        loop {
            match h.send_feature_report(&frame) {
                Ok(()) => break,
                Err(e) if attempt >= 3 => return Err(e.into()),
                Err(_) => {
                    attempt += 1;
                    pause(70);
                }
            }
        }
    }
    Ok(())
}

fn cable_read(h: &HidDevice, rcmd: u8, sub: u8, len: usize) -> Result<Vec<u8>> {
    let total = len.div_ceil(512);
    let mut out = Vec::with_capacity(len);
    for idx in 0..total {
        let clen = (len - idx * 512).min(512);
        h.send_feature_report(&proto::cable_read_header(
            rcmd,
            sub,
            idx as u8,
            total as u8,
            clen as u16,
        ))?;
        pause(20);
        let mut buf = [0u8; 520];
        buf[0] = 0x06;
        h.get_feature_report(&mut buf)?;
        out.extend_from_slice(&buf[8..8 + clen]);
    }
    Ok(out)
}

// ---- receiver: 20-byte output/input reports, report id 0x13 ----

enum Ack {
    Ok,
    Crc,
    Timeout,
}

fn write_retry(h: &HidDevice, pkt: &[u8]) -> Result<()> {
    let mut attempt = 1;
    loop {
        match h.write(pkt) {
            Ok(_) => return Ok(()),
            Err(e) if attempt >= 4 => return Err(e.into()),
            Err(_) => {
                attempt += 1;
                pause(10);
            }
        }
    }
}

fn wait_ack(h: &HidDevice, cmd: u8, idx: u8, timeout_ms: u64) -> Result<Ack> {
    let mut buf = [0u8; 20];
    let deadline = Instant::now() + Duration::from_millis(timeout_ms);
    loop {
        let rem = deadline.saturating_duration_since(Instant::now());
        if rem.is_zero() {
            return Ok(Ack::Timeout);
        }
        let ms = rem.as_millis().clamp(1, i32::MAX as u128) as i32;
        if h.read_timeout(&mut buf, ms)? == 0 {
            return Ok(Ack::Timeout);
        }
        if buf[0] == 0xFF {
            bail!("receptor recusou o comando {cmd:#04x}");
        }
        if buf[0] != 0x13 || buf[1] != cmd {
            continue;
        }
        if buf[2] & 0x80 != 0 {
            return Ok(Ack::Crc);
        }
        if buf[3] == idx {
            return Ok(Ack::Ok);
        }
    }
}

fn dongle_write(h: &HidDevice, cmd: u8, sub: u8, data: &[u8], delay: u64) -> Result<()> {
    let ack = (cmd & 0x80) == 0 && cmd != 0x06;
    if ack {
        let mut stale = [0u8; 20];
        while h.read_timeout(&mut stale, 0)? > 0 {}
    }
    for pkt in proto::dongle_packets(cmd, sub, data) {
        pause(delay);
        let mut retries = 0;
        let timeout_ms = if pkt[3] == 0 { 600 } else { 300 };
        loop {
            write_retry(h, &pkt)?;
            if !ack {
                break;
            }
            match wait_ack(h, cmd, pkt[3], timeout_ms)? {
                Ack::Ok => break,
                Ack::Crc => {
                    retries += 1;
                    ensure!(
                        retries <= 5,
                        "receptor: erro de CRC persistente no comando {cmd:#04x}"
                    );
                }
                Ack::Timeout => {
                    retries += 1;
                    ensure!(retries <= 5, "receptor sem resposta ao comando {cmd:#04x}");
                }
            }
        }
    }
    Ok(())
}

fn dongle_read(h: &HidDevice, cmd: u8, sub: u8, len: usize) -> Result<Vec<u8>> {
    let req = proto::dongle_read_request(cmd, sub);
    // Read-only, so retrying is safe; the receiver drops whole replies now and then (more after idle).
    for _ in 0..5 {
        // Drop stale replies from earlier requests, or they get matched to this one.
        let mut stale = [0u8; 20];
        while h.read_timeout(&mut stale, 0)? > 0 {}
        write_retry(h, &req)?;
        let mut chunks: Vec<Option<Vec<u8>>> = Vec::new();
        let mut buf = [0u8; 20];
        loop {
            let timeout = if chunks.is_empty() { 1000 } else { 400 };
            if h.read_timeout(&mut buf, timeout)? == 0 {
                break;
            }
            if buf[0] != 0x13 || (buf[1] & 0x7F) != (cmd & 0x7F) || buf[4] >> 4 != sub {
                continue;
            }
            let total = (buf[2] & 0x7F) as usize;
            let idx = buf[3] as usize;
            let l = (buf[4] & 0x0F) as usize;
            if chunks.is_empty() {
                chunks = vec![None; total];
            }
            if total == 0 || total != chunks.len() || idx >= total {
                continue;
            }
            chunks[idx].get_or_insert_with(|| buf[5..5 + l].to_vec());
            if chunks.iter().all(Option::is_some) {
                break;
            }
        }
        if chunks.is_empty() || chunks.iter().any(Option::is_none) {
            continue;
        }
        let data: Vec<u8> = chunks
            .into_iter()
            .flat_map(Option::unwrap_or_default)
            .collect();
        // Observed: a 512-byte key layer comes back as 36 packets (504 bytes); the tail is unused slots.
        if data.len() + 14 >= len {
            let mut out = data;
            out.resize(len, 0);
            return Ok(out);
        }
    }
    bail!("receptor sem resposta à leitura (cmd {cmd:#04x})")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn valid_snapshot() -> Snapshot {
        let mut led = vec![0u8; 128];
        led[126..128].copy_from_slice(&[0x5A, 0xA5]);
        let mut layer = vec![0u8; 512];
        layer[..4].copy_from_slice(&[0, 0, 0, 0x29]);
        Snapshot {
            led,
            table: vec![],
            perkey: vec![0; 384],
            layers: [layer.clone(), layer],
            macros: vec![],
        }
    }

    #[test]
    fn oem_process_detection_errors_block_writes() {
        let err = ensure_oem_not_running(Err(anyhow::anyhow!("tasklist unavailable"))).unwrap_err();
        assert!(err.to_string().contains("tasklist unavailable"));
        assert!(ensure_oem_not_running(Ok(true)).is_err());
        assert!(ensure_oem_not_running(Ok(false)).is_ok());
    }

    #[test]
    fn readback_requires_exact_bytes() {
        assert!(verify_readback(&[1, 2, 3], &[1, 2, 3], "test").is_ok());
        assert!(verify_readback(&[1, 2, 3], &[1, 2, 4], "test").is_err());
    }

    #[test]
    fn knob_setting_requires_receiver_transport() {
        assert!(ensure_knob_supported(Kind::Dongle).is_ok());
        assert!(ensure_knob_supported(Kind::Cable).is_err());
    }

    #[test]
    fn palette_writes_require_usb_transport() {
        assert!(ensure_palette_supported(Kind::Cable).is_ok());
        assert!(ensure_palette_supported(Kind::Dongle).is_err());
    }

    #[test]
    fn restore_data_is_validated_before_device_io() {
        assert!(prepare_restore(&valid_snapshot()).is_ok());

        let mut empty_layer = valid_snapshot();
        empty_layer.layers[0] = vec![0; 512];
        assert!(prepare_restore(&empty_layer).is_err());

        let mut invalid_palette = valid_snapshot();
        invalid_palette.table = vec![0; 512];
        assert!(prepare_restore(&invalid_palette).is_err());
    }
}
