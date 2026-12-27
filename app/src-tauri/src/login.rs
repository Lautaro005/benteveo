//! Abrir al iniciar la sesión, por la vía de macOS: figura en Ajustes y se puede apagar también desde ahí.

use objc2_service_management::{SMAppService, SMAppServiceStatus};

pub fn on() -> bool {
    // SAFETY: consulta sin efectos.
    unsafe { SMAppService::mainAppService().status() == SMAppServiceStatus::Enabled }
}

pub fn set(on: bool) -> bool {
    // SAFETY: registra o quita a la propia app.
    let r = unsafe {
        let s = SMAppService::mainAppService();
        if on { s.registerAndReturnError() } else { s.unregisterAndReturnError() }
    };
    r.is_ok()
}
