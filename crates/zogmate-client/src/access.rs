//! Ce que Windows laisse faire à Zogmate : le micro, la webcam, et les
//! connexions entrantes quand on héberge. Beaucoup de gens refusent la question
//! de Windows par réflexe, et Windows ne la repose jamais : il faut donc savoir
//! qu'il a refusé, et mener au bon réglage.

use std::sync::atomic::{AtomicU32, Ordering};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum What {
    Mic,
    Camera,
    /// Les amis qui viennent sur mon serveur, à travers le pare-feu.
    Guests,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Access {
    /// Ce système ne le dit pas : on fait comme si c'était permis.
    #[default]
    Unknown,
    Allowed,
    /// Windows posera la question au premier usage.
    Ask,
    /// Refusé, pour Zogmate ou pour toutes les applications.
    Refused,
}

/// Peut prendre quelques dixièmes de seconde pour [`What::Guests`]. À ne pas
/// appeler depuis le thread de la fenêtre : COM y traiterait ses messages.
pub fn of(what: What) -> Access {
    platform::of(what)
}

/// Ouvre la page de Windows où l'on redonne ce droit.
pub fn open_settings(what: What) -> std::io::Result<()> {
    platform::open_settings(what)
}

/// Windows peut-il poser ces questions ici ?
pub fn asks() -> bool {
    platform::asks()
}

static GRANTS: AtomicU32 = AtomicU32::new(0);

/// Le micro vient d'être rendu : un flux ouvert pendant le refus ne donnerait
/// que des zéros, il faut le rouvrir.
pub fn mic_granted() {
    GRANTS.fetch_add(1, Ordering::Relaxed);
}

pub(crate) fn mic_grants() -> u32 {
    GRANTS.load(Ordering::Relaxed)
}

#[cfg(windows)]
mod platform {
    use super::{Access, What};
    use windows::Security::Authorization::AppCapabilityAccess::{
        AppCapability, AppCapabilityAccessStatus as Status,
    };
    use windows::Win32::Foundation::VARIANT_TRUE;
    use windows::Win32::NetworkManagement::WindowsFirewall::{
        INetFwPolicy2, INetFwRule, NET_FW_ACTION_BLOCK, NET_FW_PROFILE_TYPE2, NET_FW_RULE_DIR_IN,
        NetFwPolicy2,
    };
    use windows::Win32::System::Com::{
        CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx,
        CoUninitialize, IDispatch,
    };
    use windows::Win32::System::Ole::IEnumVARIANT;
    use windows::Win32::System::Variant::VARIANT;
    use windows::core::{HSTRING, Interface, Result};

    pub fn asks() -> bool {
        true
    }

    pub fn of(what: What) -> Access {
        let state = match what {
            What::Mic => capability("microphone"),
            What::Camera => capability("webcam"),
            What::Guests => blocked().map(|no| if no { Access::Refused } else { Access::Allowed }),
        };
        state.unwrap_or_else(|e| {
            tracing::debug!("autorisation {what:?} : {e}");
            Access::Unknown
        })
    }

    /// Marche aussi hors du Store : c'est alors le réglage des applications de
    /// bureau qui répond. Chrome fait de même.
    fn capability(name: &str) -> Result<Access> {
        let status = AppCapability::Create(&HSTRING::from(name))?.CheckAccess()?;
        Ok(match status {
            Status::Allowed => Access::Allowed,
            Status::UserPromptRequired => Access::Ask,
            Status::DeniedByUser | Status::DeniedBySystem => Access::Refused,
            _ => Access::Unknown,
        })
    }

    /// Le pare-feu refuse-t-il ceux qui viennent ? Répondre « Annuler » à sa
    /// question crée une règle de blocage pour l'application.
    fn blocked() -> Result<bool> {
        struct Com;
        impl Drop for Com {
            fn drop(&mut self) {
                // SAFETY : fait pendant à `CoInitializeEx`, sur le même thread.
                unsafe { CoUninitialize() }
            }
        }
        let Ok(exe) = std::env::current_exe() else {
            return Ok(false);
        };
        let exe = exe.to_string_lossy().to_lowercase();
        // SAFETY : appels COM sur ce thread, avec des objets qui ne le quittent
        // pas. On ne fait que lire les règles.
        unsafe {
            CoInitializeEx(None, COINIT_MULTITHREADED).ok()?;
            let _com = Com;
            let policy: INetFwPolicy2 =
                CoCreateInstance(&NetFwPolicy2, None, CLSCTX_INPROC_SERVER)?;
            // Les réseaux où l'on est en ce moment, si le pare-feu y est allumé.
            let mut now = policy.CurrentProfileTypes()?;
            for bit in [1, 2, 4] {
                if now & bit != 0
                    && policy.get_FirewallEnabled(NET_FW_PROFILE_TYPE2(bit))? != VARIANT_TRUE
                {
                    now &= !bit;
                }
            }
            let all: IEnumVARIANT = policy.Rules()?._NewEnum()?.cast()?;
            loop {
                let mut slot = [VARIANT::default()];
                let mut got = 0;
                all.Next(&mut slot, &mut got).ok()?;
                if got == 0 {
                    return Ok(false);
                }
                let Ok(rule) = IDispatch::try_from(&slot[0]).and_then(|d| d.cast::<INetFwRule>())
                else {
                    continue;
                };
                let ours = (rule.ApplicationName())
                    .is_ok_and(|a| !a.is_empty() && a.to_string().to_lowercase() == exe);
                if ours
                    && rule.Action()? == NET_FW_ACTION_BLOCK
                    && rule.Direction()? == NET_FW_RULE_DIR_IN
                    && rule.Enabled()? == VARIANT_TRUE
                    && rule.Profiles()? & now != 0
                {
                    return Ok(true);
                }
            }
        }
    }

    pub fn open_settings(what: What) -> std::io::Result<()> {
        match what {
            What::Mic => open::that("ms-settings:privacy-microphone"),
            What::Camera => open::that("ms-settings:privacy-webcam"),
            // La page « Applications autorisées » du pare-feu.
            What::Guests => std::process::Command::new("control.exe")
                .args(["/name", "Microsoft.WindowsFirewall"])
                .args(["/page", "pageConfigureApps"])
                .spawn()
                .map(drop),
        }
    }
}

/// Ailleurs, rien n'est demandé. En développement, `ZOGMATE_FAKE_ACCESS` donne
/// un fichier qui contient ce qu'on veut voir : « micro=refus webcam=demande
/// amis=refus ». Il est relu à chaque fois, pour voir le droit revenir.
#[cfg(not(windows))]
mod platform {
    use super::{Access, What};

    fn fake() -> Option<String> {
        #[cfg(debug_assertions)]
        if let Some(path) = std::env::var_os("ZOGMATE_FAKE_ACCESS") {
            return Some(std::fs::read_to_string(path).unwrap_or_default());
        }
        None
    }

    pub fn asks() -> bool {
        fake().is_some()
    }

    pub fn of(what: What) -> Access {
        let Some(said) = fake() else {
            return Access::Unknown;
        };
        let name = match what {
            What::Mic => "micro=",
            What::Camera => "webcam=",
            What::Guests => "amis=",
        };
        match said.split_whitespace().find_map(|w| w.strip_prefix(name)) {
            Some("refus") => Access::Refused,
            Some("demande") => Access::Ask,
            _ => Access::Allowed,
        }
    }

    pub fn open_settings(_what: What) -> std::io::Result<()> {
        Err(std::io::ErrorKind::Unsupported.into())
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    /// Les vraies réponses de Windows dépendent de la machine ; l'exécutable des
    /// tests, lui, n'a jamais été refusé par personne.
    #[test]
    fn windows_answers() {
        assert_ne!(of(What::Mic), Access::Unknown);
        assert_ne!(of(What::Camera), Access::Unknown);
        assert_eq!(of(What::Guests), Access::Allowed);
    }
}
