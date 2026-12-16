//! dono: W3
//! `ShellExecute` de URL, caminho ou nome de app.

use relay_core::platform::PlatformError;

/// Valida o alvo e devolve-o sem espaços nas pontas. Aceita URL http(s), caminho e nome de app;
/// rejeita vazio e caracteres de controle (incluindo NUL, que truncaria a string do Win32).
pub fn validate_target(target: &str) -> Result<&str, PlatformError> {
    let t = target.trim();
    if t.is_empty() {
        return Err(PlatformError::Platform("alvo vazio".into()));
    }
    if t.chars().any(char::is_control) {
        return Err(PlatformError::Platform(
            "alvo com caractere de controle".into(),
        ));
    }
    Ok(t)
}

#[cfg(windows)]
pub fn open_target(target: &str) -> Result<(), PlatformError> {
    use windows::Win32::UI::Shell::ShellExecuteW;
    use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
    use windows::core::{HSTRING, w};

    let target = HSTRING::from(validate_target(target)?);
    // SAFETY: strings terminadas em NUL que vivem até o fim da chamada.
    let result = unsafe { ShellExecuteW(None, w!("open"), &target, None, None, SW_SHOWNORMAL) };
    // Sucesso é qualquer valor > 32 (contrato do ShellExecute).
    if result.0 as usize > 32 {
        Ok(())
    } else {
        Err(PlatformError::Platform(format!(
            "ShellExecuteW falhou (código {})",
            result.0 as usize
        )))
    }
}

#[cfg(not(windows))]
pub fn open_target(target: &str) -> Result<(), PlatformError> {
    validate_target(target)?;
    Err(PlatformError::Unsupported)
}

/// `ERROR_CANCELLED`: a pessoa disse "Não" no UAC.
pub const UAC_DECLINED: u32 = 1223;

/// Roda `file params` como administrador (o Windows mostra o UAC), sem janela, e espera até
/// `timeout_ms`. `Ok(código de saída)`; recusa no UAC vira `Err` com texto próprio.
#[cfg(windows)]
pub fn run_elevated(file: &str, params: &str, timeout_ms: u32) -> Result<u32, PlatformError> {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Threading::{GetExitCodeProcess, WaitForSingleObject};
    use windows::Win32::UI::Shell::{SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW, ShellExecuteExW};
    use windows::Win32::UI::WindowsAndMessaging::SW_HIDE;
    use windows::core::{HRESULT, HSTRING, PCWSTR, w};

    let file = HSTRING::from(file);
    let params = HSTRING::from(params);
    let mut info = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOCLOSEPROCESS,
        lpVerb: w!("runas"),
        lpFile: PCWSTR(file.as_ptr()),
        lpParameters: PCWSTR(params.as_ptr()),
        nShow: SW_HIDE.0,
        ..Default::default()
    };
    // SAFETY: `info` e as strings vivem até o fim da chamada; o handle do processo é fechado
    // abaixo.
    unsafe {
        if let Err(e) = ShellExecuteExW(&mut info) {
            return Err(PlatformError::Platform(
                if e.code() == HRESULT::from_win32(UAC_DECLINED) {
                    "permissão de administrador recusada no UAC".into()
                } else {
                    format!("não foi possível pedir permissão de administrador: {e}")
                },
            ));
        }
        if info.hProcess.is_invalid() {
            return Ok(0);
        }
        let _ = WaitForSingleObject(info.hProcess, timeout_ms);
        let mut code = 0u32;
        let got = GetExitCodeProcess(info.hProcess, &mut code);
        let _ = CloseHandle(info.hProcess);
        got.map_err(|e| PlatformError::Platform(format!("GetExitCodeProcess: {e}")))?;
        Ok(code)
    }
}

#[cfg(not(windows))]
pub fn run_elevated(_file: &str, _params: &str, _timeout_ms: u32) -> Result<u32, PlatformError> {
    Err(PlatformError::Unsupported)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aceita_url_caminho_e_nome() {
        assert_eq!(
            validate_target("https://example.com/a?b=1").unwrap(),
            "https://example.com/a?b=1"
        );
        assert!(validate_target("http://localhost:3000").is_ok());
        assert!(validate_target(r"C:\Program Files\App\app.exe").is_ok());
        assert_eq!(validate_target("  notepad  ").unwrap(), "notepad");
    }

    #[test]
    fn rejeita_vazio_e_controle() {
        assert!(validate_target("").is_err());
        assert!(validate_target("   \t").is_err());
        assert!(validate_target("a\0b").is_err());
        assert!(validate_target("a\nb").is_err());
    }
}
