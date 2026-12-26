//! Capture d'un écran par la carte graphique (« Desktop Duplication »).
//!
//! C'est l'image envoyée à l'écran, y compris celle d'un jeu en plein écran
//! exclusif, que GDI rend noire. Rien n'est chargé dans le jeu ni lu chez lui.

use anyhow::{Context, Result, bail};
use windows::Win32::Foundation::HMODULE;
use windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE_UNKNOWN;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Dxgi::*;
use windows_core::Interface;

pub struct Duplicate {
    /// Nom que Windows donne à l'écran.
    pub name: [u16; 32],
    /// Coin haut gauche de l'écran dans le bureau.
    pub origin: (i32, i32),
    device: ID3D11Device,
    context: ID3D11DeviceContext,
    output: IDXGIOutputDuplication,
    /// Dernière image, là où le processeur peut la lire, et sa taille.
    image: Option<(ID3D11Texture2D, (u32, u32))>,
}

impl Duplicate {
    pub fn open(name: [u16; 32]) -> Result<Self> {
        unsafe {
            let factory: IDXGIFactory1 = CreateDXGIFactory1()?;
            let mut adapters = 0;
            // L'écran se copie depuis la carte graphique où il est branché.
            while let Ok(adapter) = factory.EnumAdapters1(adapters) {
                adapters += 1;
                let mut outputs = 0;
                while let Ok(output) = adapter.EnumOutputs(outputs) {
                    outputs += 1;
                    let desc = output.GetDesc()?;
                    if desc.DeviceName != name {
                        continue;
                    }
                    if desc.Rotation != DXGI_MODE_ROTATION_IDENTITY
                        && desc.Rotation != DXGI_MODE_ROTATION_UNSPECIFIED
                    {
                        bail!("écran pivoté");
                    }
                    let (mut device, mut context) = (None, None);
                    D3D11CreateDevice(
                        &adapter,
                        D3D_DRIVER_TYPE_UNKNOWN,
                        HMODULE::default(),
                        D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                        None,
                        D3D11_SDK_VERSION,
                        Some(&mut device),
                        None,
                        Some(&mut context),
                    )?;
                    let device = device.context("carte graphique indisponible")?;
                    let context = context.context("carte graphique indisponible")?;
                    let output = output.cast::<IDXGIOutput1>()?.DuplicateOutput(&device)?;
                    let at = desc.DesktopCoordinates;
                    return Ok(Self {
                        name,
                        origin: (at.left, at.top),
                        device,
                        context,
                        output,
                        image: None,
                    });
                }
            }
        }
        bail!("écran introuvable")
    }

    /// Prend la dernière image affichée et donne sa taille. `None` : rien n'a
    /// encore été affiché. Une erreur demande de rouvrir.
    pub fn refresh(&mut self) -> Result<Option<(u32, u32)>> {
        // Seule la première image se fait attendre.
        let wait = if self.image.is_some() { 0 } else { 50 };
        unsafe {
            let mut info = DXGI_OUTDUPL_FRAME_INFO::default();
            let mut resource = None;
            match self.output.AcquireNextFrame(wait, &mut info, &mut resource) {
                Ok(()) => {
                    // Zéro : seule la souris a bougé.
                    let kept = match resource {
                        Some(r) if info.LastPresentTime != 0 => self.keep(&r),
                        _ => Ok(()),
                    };
                    self.output.ReleaseFrame()?;
                    kept?;
                }
                Err(e) if e.code() == DXGI_ERROR_WAIT_TIMEOUT => {}
                Err(e) => return Err(e.into()),
            }
        }
        Ok(self.image.as_ref().map(|(_, size)| *size))
    }

    unsafe fn keep(&mut self, resource: &IDXGIResource) -> Result<()> {
        unsafe {
            let texture: ID3D11Texture2D = resource.cast()?;
            let mut desc = D3D11_TEXTURE2D_DESC::default();
            texture.GetDesc(&mut desc);
            if desc.Format != DXGI_FORMAT_B8G8R8A8_UNORM {
                bail!("format d'image inattendu ({})", desc.Format.0);
            }
            let size = (desc.Width, desc.Height);
            if self.image.as_ref().is_none_or(|(_, s)| *s != size) {
                desc.MipLevels = 1;
                desc.ArraySize = 1;
                desc.SampleDesc.Count = 1;
                desc.SampleDesc.Quality = 0;
                desc.Usage = D3D11_USAGE_STAGING;
                desc.BindFlags = 0;
                desc.CPUAccessFlags = D3D11_CPU_ACCESS_READ.0 as u32;
                desc.MiscFlags = 0;
                let mut copy = None;
                self.device.CreateTexture2D(&desc, None, Some(&mut copy))?;
                self.image = Some((copy.context("mémoire graphique pleine")?, size));
            }
            if let Some((copy, _)) = &self.image {
                self.context.CopyResource(copy, &texture);
            }
        }
        Ok(())
    }

    /// Recopie la dernière image dans `out` (BGRA, lignes de haut en bas), qui
    /// doit avoir exactement sa taille.
    pub fn read(&self, out: &mut [u8]) -> Result<()> {
        let (copy, (w, h)) = self.image.as_ref().context("pas encore d'image")?;
        let row = *w as usize * 4;
        if out.len() != row * *h as usize {
            bail!("taille d'image inattendue");
        }
        unsafe {
            let mut map = D3D11_MAPPED_SUBRESOURCE::default();
            self.context
                .Map(copy, 0, D3D11_MAP_READ, 0, Some(&mut map))?;
            for (y, line) in out.chunks_exact_mut(row).enumerate() {
                let from = (map.pData as *const u8).add(y * map.RowPitch as usize);
                line.copy_from_slice(std::slice::from_raw_parts(from, row));
            }
            self.context.Unmap(copy, 0);
        }
        Ok(())
    }
}
