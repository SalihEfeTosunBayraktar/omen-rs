use std::cell::RefCell;
use std::collections::HashMap;

use windows::Win32::System::Wmi::IWbemServices;

use crate::hardware::wmi_com::{connect_wmi_namespace, ComGuard};
use crate::model::error::HardwareError;

// İş parçacığı yerel kalıcı COM/WMI oturum havuzu / Thread-local persistent COM/WMI session cache
struct ThreadWmiCache {
    services: HashMap<String, IWbemServices>,
    instance_paths: HashMap<String, String>,
    _com: Option<ComGuard>,
}

impl ThreadWmiCache {
    fn new() -> Self {
        Self {
            services: HashMap::new(),
            instance_paths: HashMap::new(),
            _com: None,
        }
    }

    fn ensure_services(&mut self, namespace: &str) -> Result<IWbemServices, HardwareError> {
        if self._com.is_none() {
            self._com = Some(ComGuard::init()?);
        }
        if let Some(svc) = self.services.get(namespace) {
            return Ok(svc.clone());
        }
        let svc = connect_wmi_namespace(namespace)?;
        self.services.insert(namespace.to_string(), svc.clone());
        Ok(svc)
    }

    fn invalidate(&mut self, namespace: &str) {
        self.services.remove(namespace);
        self.instance_paths.remove(namespace);
    }
}

impl Drop for ThreadWmiCache {
    fn drop(&mut self) {
        // CoUninitialize çağrılmadan önce tüm WMI arayüzleri bırakılır / Drops COM proxies before CoUninitialize
        self.services.clear();
        self.instance_paths.clear();
    }
}

thread_local! {
    static WMI_CACHE: RefCell<ThreadWmiCache> = RefCell::new(ThreadWmiCache::new());
}

// Belirtilen ad alanı için kalıcı IWbemServices oturumu döndürür / Returns cached IWbemServices
pub fn get_cached_services(namespace: &str) -> Result<IWbemServices, HardwareError> {
    WMI_CACHE.with(|cell| cell.borrow_mut().ensure_services(namespace))
}

// Ad alanı için önbelleğe alınmış örnek yolunu okur veya çözer / Gets or resolves cached instance path
pub fn get_or_resolve_instance_path<F>(
    namespace: &str,
    resolver: F,
) -> Result<String, HardwareError>
where
    F: FnOnce(&IWbemServices) -> Result<String, HardwareError>,
{
    if let Some(path) = WMI_CACHE.with(|cell| cell.borrow().instance_paths.get(namespace).cloned())
    {
        return Ok(path);
    }
    let services = get_cached_services(namespace)?;
    let path = resolver(&services)?;
    WMI_CACHE.with(|cell| {
        cell.borrow_mut()
            .instance_paths
            .insert(namespace.to_string(), path.clone());
    });
    Ok(path)
}

// Bağlantı koptuğunda önbelleği temizler / Invalidates cached WMI session for reconnect
pub fn invalidate_cached_session(namespace: &str) {
    WMI_CACHE.with(|cell| cell.borrow_mut().invalidate(namespace));
}
