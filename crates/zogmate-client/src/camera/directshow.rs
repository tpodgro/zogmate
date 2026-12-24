//! Webcams virtuelles (Logi Capture, OBS…) : elles s'annoncent par DirectShow,
//! l'ancienne méthode de Windows, et Media Foundation ne les voit pas.

use super::{CameraInfo, Frame, Pixels, format_rank, id_from, to_bgra};
use anyhow::{Context, Result, anyhow, bail};
use std::ffi::c_void;
use std::time::{Duration, Instant};
use windows::Win32::Media::DirectShow::{
    IAMStreamConfig, IBaseFilter, ICreateDevEnum, IGraphBuilder, IMediaControl, IMediaFilter, IPin,
    PIN_DIRECTION, PINDIR_INPUT, PINDIR_OUTPUT, VIDEO_STREAM_CONFIG_CAPS,
};
use windows::Win32::Media::MediaFoundation::{
    AM_MEDIA_TYPE, CLSID_FilterGraph, CLSID_SystemDeviceEnum, CLSID_VideoInputDeviceCategory,
    FORMAT_VideoInfo, FORMAT_VideoInfo2, MEDIATYPE_Video, VIDEOINFOHEADER, VIDEOINFOHEADER2,
};
use windows::Win32::System::Com::StructuredStorage::IPropertyBag;
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree,
    CoUninitialize, CreateBindCtx, IMoniker,
};
use windows::Win32::System::Variant::VARIANT;
use windows::core::{BOOL, GUID, HRESULT, IUnknown, IUnknown_Vtbl, Interface, interface, w};

const CLSID_SAMPLE_GRABBER: GUID = GUID::from_u128(0xc1f400a0_3f08_11d3_9f0b_006008039e37);
const CLSID_NULL_RENDERER: GUID = GUID::from_u128(0xc1f400a4_3f08_11d3_9f0b_006008039e37);

/// Garde une copie de la dernière image qui passe (`qedit.dll`).
#[interface("6b652fff-11fe-4fce-92ad-0266b5d7c78f")]
unsafe trait ISampleGrabber: IUnknown {
    fn SetOneShot(&self, on: BOOL) -> HRESULT;
    fn SetMediaType(&self, kind: *const AM_MEDIA_TYPE) -> HRESULT;
    fn GetConnectedMediaType(&self, kind: *mut AM_MEDIA_TYPE) -> HRESULT;
    fn SetBufferSamples(&self, on: BOOL) -> HRESULT;
    fn GetCurrentBuffer(&self, size: *mut i32, buffer: *mut i32) -> HRESULT;
}

/// COM, prêt sur ce thread tant que cette valeur existe.
struct Com;
impl Com {
    fn start() -> Result<Self> {
        // SAFETY : appelée sur un thread à nous, fermée dans `drop`.
        unsafe { CoInitializeEx(None, COINIT_MULTITHREADED).ok()? };
        Ok(Self)
    }
}
impl Drop for Com {
    fn drop(&mut self) {
        // SAFETY : fait pendant à `start`, sur le même thread.
        unsafe { CoUninitialize() };
    }
}

fn devices() -> Result<Vec<(CameraInfo, IMoniker)>> {
    let mut all = Vec::new();
    // SAFETY : appels COM ordinaires ; les chaînes rendues sont libérées.
    unsafe {
        let find: ICreateDevEnum =
            CoCreateInstance(&CLSID_SystemDeviceEnum, None, CLSCTX_INPROC_SERVER)?;
        let mut list = None;
        find.CreateClassEnumerator(&CLSID_VideoInputDeviceCategory, &mut list, 0)?;
        // Aucune webcam : Windows ne rend pas de liste.
        let Some(list) = list else { return Ok(all) };
        let bind = CreateBindCtx(0)?;
        loop {
            let mut one = [None];
            let mut got = 0;
            if list.Next(&mut one, Some(&mut got)).is_err() || got == 0 {
                break;
            }
            let Some(moniker) = one[0].take() else { break };
            let Ok(path) = moniker.GetDisplayName(&bind, None::<&IMoniker>) else {
                continue;
            };
            let link = path.to_string().unwrap_or_default();
            CoTaskMemFree(Some(path.0 as *const c_void));
            let Ok(bag) = moniker.BindToStorage::<_, _, IPropertyBag>(&bind, None::<&IMoniker>)
            else {
                continue;
            };
            let mut name = VARIANT::default();
            let read = bag.Read(w!("FriendlyName"), &mut name, None);
            let name = match read {
                Ok(()) => name.to_string(),
                Err(_) => "Webcam".into(),
            };
            let id = id_from(&link);
            all.push((CameraInfo { id, name }, moniker));
        }
    }
    Ok(all)
}

pub fn list() -> Result<Vec<CameraInfo>> {
    std::thread::spawn(|| {
        let _com = Com::start()?;
        Ok(devices()?.into_iter().map(|(info, _)| info).collect())
    })
    .join()
    .map_err(|_| anyhow!("la recherche a échoué"))?
}

/// Sous-type d'une image vidéo décrite par un code de quatre lettres.
const fn fourcc(code: &[u8; 4]) -> GUID {
    let n = u32::from_le_bytes(*code) as u128;
    GUID::from_u128((n << 96) | 0x0000_0010_8000_00aa_0038_9b71)
}

const KINDS: [(GUID, Pixels); 7] = [
    (fourcc(b"NV12"), Pixels::Nv12),
    (fourcc(b"YUY2"), Pixels::Yuy2),
    (fourcc(b"I420"), Pixels::I420),
    (fourcc(b"IYUV"), Pixels::I420),
    (
        GUID::from_u128(0xe436eb7e_524f_11ce_9f53_0020af0ba770),
        Pixels::Rgb32,
    ),
    (
        GUID::from_u128(0xe436eb7d_524f_11ce_9f53_0020af0ba770),
        Pixels::Rgb24,
    ),
    (fourcc(b"MJPG"), Pixels::Jpeg),
];

/// Largeur, hauteur (négative : lignes de haut en bas), format et cadence.
struct Shape {
    w: i32,
    h: i32,
    pixels: Pixels,
    fps: f32,
}

/// SAFETY : `t` doit décrire un format rempli par DirectShow.
unsafe fn shape(t: &AM_MEDIA_TYPE) -> Option<Shape> {
    let pixels = KINDS.iter().find(|(g, _)| *g == t.subtype)?.1;
    let len = t.cbFormat as usize;
    // SAFETY : taille et type du bloc vérifiés avant chaque lecture.
    let (bmi, every) = unsafe {
        if t.pbFormat.is_null() {
            return None;
        } else if t.formattype == FORMAT_VideoInfo && len >= size_of::<VIDEOINFOHEADER>() {
            let v = std::ptr::read_unaligned(t.pbFormat as *const VIDEOINFOHEADER);
            (v.bmiHeader, v.AvgTimePerFrame)
        } else if t.formattype == FORMAT_VideoInfo2 && len >= size_of::<VIDEOINFOHEADER2>() {
            let v = std::ptr::read_unaligned(t.pbFormat as *const VIDEOINFOHEADER2);
            (v.bmiHeader, v.AvgTimePerFrame)
        } else {
            return None;
        }
    };
    let sane = |n: i32| (1..=8192).contains(&n.unsigned_abs());
    (bmi.biWidth > 0 && sane(bmi.biWidth) && sane(bmi.biHeight)).then_some(Shape {
        w: bmi.biWidth,
        h: bmi.biHeight,
        pixels,
        fps: if every > 0 { 1e7 / every as f32 } else { 30.0 },
    })
}

/// Libère ce qu'un format a réservé.
unsafe fn clear(t: &mut AM_MEDIA_TYPE) {
    // SAFETY : bloc réservé par COM, oublié juste après.
    unsafe {
        CoTaskMemFree(Some(t.pbFormat as *const c_void));
        t.pbFormat = std::ptr::null_mut();
        t.cbFormat = 0;
        std::mem::ManuallyDrop::drop(&mut t.pUnk);
        t.pUnk = std::mem::ManuallyDrop::new(None);
    }
}

/// Demande à la webcam son format le plus proche de 1280 × 720. Le sous-type
/// retenu, si elle laisse choisir.
unsafe fn choose(config: &IAMStreamConfig) -> Option<GUID> {
    // SAFETY : chaque format rendu est libéré après usage, et `caps` a la
    // taille annoncée.
    unsafe {
        let (mut count, mut size) = (0, 0);
        config.GetNumberOfCapabilities(&mut count, &mut size).ok()?;
        if size as usize != size_of::<VIDEO_STREAM_CONFIG_CAPS>() {
            return None;
        }
        let mut best: Option<(u64, i32, GUID)> = None;
        let each = |i: i32, f: &mut dyn FnMut(&AM_MEDIA_TYPE)| {
            let mut caps = VIDEO_STREAM_CONFIG_CAPS::default();
            let mut t = std::ptr::null_mut();
            let caps = &mut caps as *mut _ as *mut u8;
            if config.GetStreamCaps(i, &mut t, caps).is_ok() && !t.is_null() {
                f(&*t);
                clear(&mut *t);
                CoTaskMemFree(Some(t as *const c_void));
            }
        };
        for i in 0..count {
            each(i, &mut |t| {
                let Some(s) = shape(t) else { return };
                // À taille égale, un format sans décodage passe devant.
                let extra = if matches!(s.pixels, Pixels::Jpeg) {
                    1
                } else {
                    0
                };
                let rank = format_rank(s.w as u32, s.h.unsigned_abs(), s.fps) * 2 + extra;
                if best.is_none_or(|(b, ..)| rank < b) {
                    best = Some((rank, i, t.subtype));
                }
            });
        }
        let (_, i, kind) = best?;
        let mut set = false;
        each(i, &mut |t| set = config.SetFormat(t).is_ok());
        set.then_some(kind)
    }
}

/// La première broche d'un filtre dans ce sens.
unsafe fn pin(filter: &IBaseFilter, wanted: PIN_DIRECTION) -> Result<IPin> {
    // SAFETY : énumération COM ordinaire.
    unsafe {
        let all = filter.EnumPins()?;
        loop {
            let mut one = [None];
            let mut got = 0;
            all.Next(&mut one, Some(&mut got)).ok()?;
            let Some(pin) = one[0].take() else {
                bail!("cette webcam n'a pas de sortie");
            };
            if pin.QueryDirection()? == wanted {
                return Ok(pin);
            }
        }
    }
}

/// Arrête la webcam quand on n'en veut plus.
struct Running(IMediaControl);
impl Drop for Running {
    fn drop(&mut self) {
        // SAFETY : arrête le graphe, qui ne sert plus ensuite.
        let _ = unsafe { self.0.Stop() };
    }
}

/// Filme jusqu'à ce que `wanted` ou `push` réponde faux.
pub fn run(id: u64, wanted: impl Fn() -> bool, push: impl Fn(Frame) -> bool) -> Result<()> {
    let _com = Com::start()?;
    let (info, moniker) = devices()?
        .into_iter()
        .find(|(info, _)| info.id == id)
        .context("cette webcam n'est plus branchée")?;
    // SAFETY : appels COM sur ce seul thread ; les pointeurs passés vivent le
    // temps de chaque appel, et les tampons ont la taille annoncée.
    unsafe {
        let bind = CreateBindCtx(0)?;
        let source: IBaseFilter = moniker
            .BindToObject(&bind, None::<&IMoniker>)
            .map_err(|e| anyhow!("la webcam ne répond pas ({e})"))?;
        let graph: IGraphBuilder =
            CoCreateInstance(&CLSID_FilterGraph, None, CLSCTX_INPROC_SERVER)?;
        let catcher: IBaseFilter =
            CoCreateInstance(&CLSID_SAMPLE_GRABBER, None, CLSCTX_INPROC_SERVER)?;
        let end: IBaseFilter = CoCreateInstance(&CLSID_NULL_RENDERER, None, CLSCTX_INPROC_SERVER)?;
        graph.AddFilter(&source, w!("webcam"))?;
        graph.AddFilter(&catcher, w!("image"))?;
        graph.AddFilter(&end, w!("fin"))?;

        let (from, into) = (pin(&source, PINDIR_OUTPUT)?, pin(&catcher, PINDIR_INPUT)?);
        let chosen = from.cast::<IAMStreamConfig>().ok();
        let chosen = chosen.and_then(|config| choose(&config));
        let grabber: ISampleGrabber = catcher.cast()?;
        grabber.SetBufferSamples(true.into()).ok()?;
        // Branchées directement : Windows chercherait sinon un convertisseur en
        // proposant des formats incomplets, et la caméra d'OBS y plante.
        let mut linked = Err(anyhow!("aucun format commun"));
        for subtype in chosen.into_iter().chain(KINDS.map(|(kind, _)| kind)) {
            let kind = AM_MEDIA_TYPE {
                majortype: MEDIATYPE_Video,
                subtype,
                ..Default::default()
            };
            grabber.SetMediaType(&kind).ok()?;
            linked = graph.ConnectDirect(&from, &into, None).map_err(Into::into);
            if linked.is_ok() {
                break;
            }
        }
        if let Err(e) = linked {
            tracing::warn!("webcam « {} » : {e:#}", info.name);
            // Celle d'OBS n'a aucun format tant qu'elle n'a jamais servi.
            bail!("cette caméra n'envoie pas d'image : démarrez-la d'abord dans son logiciel");
        }
        let (from, into) = (pin(&catcher, PINDIR_OUTPUT)?, pin(&end, PINDIR_INPUT)?);
        graph
            .ConnectDirect(&from, &into, None)
            .context("branchement de la webcam")?;

        let mut now = AM_MEDIA_TYPE::default();
        grabber
            .GetConnectedMediaType(&mut now)
            .ok()
            .context("format de la webcam")?;
        let s = shape(&now);
        clear(&mut now);
        let s = s.context("image de webcam illisible")?;
        let (w, h) = (s.w as usize, s.h.unsigned_abs() as usize);

        // Sans horloge : le dernier filtre garderait sinon chaque image jusqu'à
        // son heure, et certaines caméras virtuelles la donnent fausse.
        graph.cast::<IMediaFilter>()?.SetSyncSource(None)?;
        let running = Running(graph.cast()?);
        running.0.Run().context("démarrage de la webcam")?;
        let mut last_seen = Instant::now();
        // Des entiers 32 bits : le tampon demandé doit être aligné.
        let (mut buffer, mut before): (Vec<i32>, Vec<i32>) = Default::default();
        while wanted() {
            std::thread::sleep(Duration::from_millis(30));
            let mut size = 0;
            let ready = grabber.GetCurrentBuffer(&mut size, std::ptr::null_mut());
            let mut fresh = false;
            if ready.is_ok() && size > 0 {
                buffer.resize((size as usize).div_ceil(4), 0);
                size = (buffer.len() * 4) as i32;
                fresh = grabber
                    .GetCurrentBuffer(&mut size, buffer.as_mut_ptr())
                    .is_ok();
            }
            if !fresh {
                if last_seen.elapsed() > Duration::from_secs(10) {
                    bail!("la webcam n'envoie pas d'image");
                }
                continue;
            }
            last_seen = Instant::now();
            if buffer == before {
                continue;
            }
            let len = (size.max(0) as usize).min(buffer.len() * 4);
            let data = std::slice::from_raw_parts(buffer.as_ptr() as *const u8, len);
            let Some(frame) = to_bgra(data, w, h, s.h > 0, s.pixels) else {
                bail!("image de webcam illisible");
            };
            if !push(frame) {
                break;
            }
            std::mem::swap(&mut buffer, &mut before);
        }
    }
    Ok(())
}
