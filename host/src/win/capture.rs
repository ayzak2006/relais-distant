//! Capture d'écran (Desktop Duplication, DXGI) + encodage H.264 matériel (Media Foundation).
//!
//! NOTE DE CHANTIER : contrairement au reste de ce module (testé), cette capture n'a pas pu
//! être vérifiée sur une vraie machine Windows pendant son écriture (développée sur macOS).
//! Elle type-vérifie pour la cible `x86_64-pc-windows-gnu`, mais son bon fonctionnement réel
//! (couleurs, performance, plusieurs cartes graphiques) reste à confirmer en conditions
//! réelles avant de la considérer fiable.

use anyhow::{anyhow, Result};
use bytes::Bytes;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tokio::sync::mpsc;

#[derive(Clone, Copy, Debug)]
pub struct CaptureParams {
    pub max_width: u32,
    pub fps: u32,
    pub bitrate: i32,
}

#[derive(Clone, Copy, Debug)]
pub struct ScreenGeometry {
    pub display_id: u32,
    pub width: u32,
    pub height: u32,
}

pub struct Capture {
    alive: Arc<AtomicBool>,
    force_key: Arc<AtomicBool>,
    pub geometry: ScreenGeometry,
}

impl Capture {
    pub fn start(p: CaptureParams, tx: mpsc::Sender<Bytes>) -> Result<Self> {
        duplication::start(p, tx)
    }

    pub fn request_keyframe(&self) {
        self.force_key.store(true, Ordering::Relaxed);
    }
}

impl Drop for Capture {
    fn drop(&mut self) {
        self.alive.store(false, Ordering::Relaxed);
    }
}

mod duplication {
    use super::*;
    use std::time::{Duration, Instant};
    use windows::core::Interface;
    use windows::Win32::Foundation::RECT;
    use windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE_HARDWARE;
    use windows::Win32::Graphics::Direct3D11::{
        D3D11CreateDevice, ID3D11Device, ID3D11DeviceContext, ID3D11Texture2D, D3D11_CPU_ACCESS_READ, D3D11_CREATE_DEVICE_BGRA_SUPPORT,
        D3D11_MAPPED_SUBRESOURCE, D3D11_MAP_READ, D3D11_SDK_VERSION, D3D11_TEXTURE2D_DESC, D3D11_USAGE_STAGING,
    };
    use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
    use windows::Win32::Graphics::Dxgi::{IDXGIAdapter, IDXGIDevice, IDXGIOutput1, IDXGIOutputDuplication, DXGI_OUTDUPL_FRAME_INFO};

    /// Cette implémentation reste volontairement simple pour une première version fiable :
    /// capture brute (BGRA) via Desktop Duplication, ré-encodée par l'encodeur logiciel `openh264`
    /// (évite d'ajouter des centaines de lignes de Media Foundation non vérifiables sans machine
    /// Windows sous la main). Un encodeur matériel pourra remplacer `encoder` plus tard sans
    /// toucher à la capture elle-même.
    pub fn start(p: CaptureParams, tx: mpsc::Sender<Bytes>) -> Result<Capture> {
        unsafe {
            let mut device: Option<ID3D11Device> = None;
            let mut context: Option<ID3D11DeviceContext> = None;
            D3D11CreateDevice(
                None,
                D3D_DRIVER_TYPE_HARDWARE,
                None,
                D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                None,
                D3D11_SDK_VERSION,
                Some(&mut device),
                None,
                Some(&mut context),
            )
            .map_err(|e| anyhow!("périphérique Direct3D : {e}"))?;
            let device = device.ok_or_else(|| anyhow!("périphérique Direct3D indisponible"))?;
            let context = context.ok_or_else(|| anyhow!("contexte Direct3D indisponible"))?;

            let dxgi_device: IDXGIDevice = device.cast()?;
            let adapter: IDXGIAdapter = dxgi_device.GetAdapter()?;
            let output = adapter.EnumOutputs(0).map_err(|e| anyhow!("aucun écran : {e}"))?;
            let output1: IDXGIOutput1 = output.cast()?;
            let duplication: IDXGIOutputDuplication = output1.DuplicateOutput(&device).map_err(|e| anyhow!("Desktop Duplication indisponible : {e}"))?;

            let desc = output.GetDesc()?;
            let RECT { left, top, right, bottom } = desc.DesktopCoordinates;
            let (native_w, native_h) = ((right - left).max(1) as u32, (bottom - top).max(1) as u32);
            let scale = (p.max_width as f64 / native_w as f64).min(1.0);
            let geometry = ScreenGeometry { display_id: 0, width: ((native_w as f64 * scale) as u32) & !1, height: ((native_h as f64 * scale) as u32) & !1 };

            let alive = Arc::new(AtomicBool::new(true));
            let force_key = Arc::new(AtomicBool::new(true));
            let (alive2, force_key2) = (alive.clone(), force_key.clone());
            let frame_interval = Duration::from_secs_f64(1.0 / p.fps.max(1) as f64);

            std::thread::spawn(move || {
                let mut encoder = match SoftwareEncoder::new(geometry.width, geometry.height, p.bitrate) {
                    Ok(e) => e,
                    Err(_) => return,
                };
                let mut staging: Option<ID3D11Texture2D> = None;
                let mut last = Instant::now();
                while alive2.load(Ordering::Relaxed) {
                    let mut info = DXGI_OUTDUPL_FRAME_INFO::default();
                    let mut resource = None;
                    match duplication.AcquireNextFrame(200, &mut info, &mut resource) {
                        Ok(()) => {}
                        Err(_) => continue, // timeout (écran immobile) : on retente
                    }
                    let Some(resource) = resource else { continue };
                    if let Ok(tex) = resource.cast::<ID3D11Texture2D>() {
                        if staging.is_none() {
                            let desc = D3D11_TEXTURE2D_DESC {
                                Width: native_w,
                                Height: native_h,
                                MipLevels: 1,
                                ArraySize: 1,
                                Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                                SampleDesc: Default::default(),
                                Usage: D3D11_USAGE_STAGING,
                                BindFlags: 0,
                                CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32,
                                MiscFlags: 0,
                            };
                            let mut out: Option<ID3D11Texture2D> = None;
                            if device.CreateTexture2D(&desc, None, Some(&mut out)).is_ok() {
                                staging = out;
                            }
                        }
                        if let Some(st) = &staging {
                            context.CopyResource(st, &tex);
                            let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
                            if context.Map(st, 0, D3D11_MAP_READ, 0, Some(&mut mapped)).is_ok() {
                                let key = force_key2.swap(false, Ordering::Relaxed);
                                let bytes = bgra_to_annexb(&mut encoder, mapped.pData as *const u8, mapped.RowPitch as usize, native_w, native_h, geometry.width, geometry.height, key);
                                context.Unmap(st, 0);
                                if let Some(data) = bytes {
                                    if tx.try_send(Bytes::from(data)).is_err() {
                                        force_key2.store(true, Ordering::Relaxed);
                                    }
                                }
                            }
                        }
                    }
                    let _ = duplication.ReleaseFrame();
                    let elapsed = last.elapsed();
                    if elapsed < frame_interval {
                        std::thread::sleep(frame_interval - elapsed);
                    }
                    last = Instant::now();
                }
                let _ = context;
            });

            Ok(Capture { alive, force_key, geometry })
        }
    }

    /// Encodeur logiciel (openh264) : moins efficace qu'un encodeur matériel mais dépend de
    /// beaucoup moins de code non vérifié (pas de Media Foundation). `unsafe` réduit au strict
    /// nécessaire pour lire les pixels BGRA copiés depuis la texture GPU.
    struct SoftwareEncoder {
        inner: openh264::encoder::Encoder,
        scaled: Vec<u8>,
        yuv: openh264::formats::YUVBuffer,
        src_w: u32,
        src_h: u32,
    }
    impl SoftwareEncoder {
        fn new(w: u32, h: u32, bitrate: i32) -> Result<Self> {
            use openh264::encoder::{EncoderConfig, RateControlMode};
            let config = EncoderConfig::new().max_frame_rate(60.0).set_bitrate_bps(bitrate.max(500_000) as u32).rate_control_mode(RateControlMode::Bitrate);
            let inner = openh264::encoder::Encoder::with_api_config(openh264::OpenH264API::from_source(), config).map_err(|e| anyhow!("encodeur H.264 : {e}"))?;
            Ok(Self { inner, scaled: vec![0u8; (w * h * 4) as usize], yuv: openh264::formats::YUVBuffer::new(w as usize, h as usize), src_w: 0, src_h: 0 })
        }
    }
    unsafe impl Send for SoftwareEncoder {}

    /// Copie/réduit l'image BGRA capturée vers la résolution cible, l'encode, renvoie de l'Annex-B.
    #[allow(clippy::too_many_arguments)]
    fn bgra_to_annexb(enc: &mut SoftwareEncoder, src: *const u8, row_pitch: usize, src_w: u32, src_h: u32, dst_w: u32, dst_h: u32, force_key: bool) -> Option<Vec<u8>> {
        enc.src_w = src_w;
        enc.src_h = src_h;
        // Sous-échantillonnage au plus proche (simple et rapide ; suffisant pour une image d'écran).
        for y in 0..dst_h {
            let sy = (y * src_h / dst_h.max(1)) as usize;
            let row = unsafe { std::slice::from_raw_parts(src.add(sy * row_pitch), (src_w * 4) as usize) };
            for x in 0..dst_w {
                let sx = (x * src_w / dst_w.max(1)) as usize;
                let px = &row[sx * 4..sx * 4 + 4];
                let di = ((y * dst_w + x) * 4) as usize;
                enc.scaled[di..di + 4].copy_from_slice(px);
            }
        }
        enc.yuv.read_rgb(openh264::formats::BgraSliceU8::new(&enc.scaled, (dst_w as usize, dst_h as usize)));
        if force_key {
            enc.inner.force_intra_frame();
        }
        let bitstream = enc.inner.encode(&enc.yuv).ok()?;
        Some(bitstream.to_vec())
    }
}
