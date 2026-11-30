//! Descargas HTTPS propias (sin `curl` ni PowerShell): ureq + rustls con los
//! certificados del sistema (`PlatformVerifier`: almacén de Windows, llavero de
//! macOS, /etc/ssl en Linux), así sirven también las CA internas de empresa.
//! El proxy se toma de HTTPS_PROXY/HTTP_PROXY/ALL_PROXY como hacía curl.
//! Se edita SOLO en `comun/` (ver `comun/sincronizar.sh`).

use std::io::{Read, Write};
use std::path::Path;
use std::time::Duration;

fn agente() -> ureq::Agent {
    let tls = ureq::tls::TlsConfig::builder().root_certs(ureq::tls::RootCerts::PlatformVerifier).build();
    let cfg = ureq::Agent::config_builder()
        .tls_config(tls)
        .user_agent(format!("{}/{}", crate::APP.nombre, env!("CARGO_PKG_VERSION")))
        .timeout_connect(Some(Duration::from_secs(20)))
        // Sin respuesta durante 60 s seguidos = caída (no limita descargas largas).
        .timeout_recv_body(None)
        .timeout_recv_response(Some(Duration::from_secs(60)))
        .build();
    ureq::Agent::new_with_config(cfg)
}

/// Mensaje corto de un fallo de red.
fn explicar(url: &str, e: ureq::Error) -> String {
    let host = url.split("://").nth(1).and_then(|r| r.split(['/', ':']).next()).unwrap_or(url);
    match e {
        ureq::Error::StatusCode(c) => format!("HTTP {c} ({url})"),
        ureq::Error::HostNotFound => format!("{host}: no se encontró el servidor (DNS)"),
        ureq::Error::ConnectionFailed => format!("{host}: no se pudo conectar"),
        ureq::Error::Timeout(_) => format!("{host}: se agotó el tiempo de espera"),
        otro => format!("{host}: {otro}"),
    }
}

fn pedir(url: &str, accept: Option<&str>) -> Result<ureq::http::Response<ureq::Body>, String> {
    let mut r = agente().get(url);
    if let Some(a) = accept {
        r = r.header("Accept", a);
    }
    r.call().map_err(|e| explicar(url, e))
}

/// Texto de `url` (máx. 16 MB).
pub fn texto(url: &str, accept: Option<&str>) -> Result<String, String> {
    let mut resp = pedir(url, accept)?;
    resp.body_mut().with_config().limit(16 << 20).read_to_string().map_err(|e| explicar(url, e))
}

/// Descarga `url` a `destino` pasando por `destino.descargando` (nunca deja un
/// archivo a medias). `avance(hechos, total)` se llama a cada trozo.
pub fn a_archivo(url: &str, destino: &Path, avance: &mut dyn FnMut(u64, Option<u64>)) -> Result<(), String> {
    let mut resp = pedir(url, None)?;
    // Comprimido en tránsito (gzip): el tamaño anunciado no es el que se escribe.
    let comprimido = resp.headers().contains_key("content-encoding");
    let total = resp.headers().get("content-length").filter(|_| !comprimido).and_then(|v| v.to_str().ok()).and_then(|v| v.parse::<u64>().ok());
    let tmp = destino.with_extension("descargando");
    let r = (|| {
        let mut f = std::fs::File::create(&tmp).map_err(|e| format!("{}: {e}", tmp.display()))?;
        let mut cuerpo = resp.body_mut().with_config().limit(u64::MAX).reader();
        let mut buf = vec![0u8; 256 << 10];
        let mut hechos = 0u64;
        loop {
            let n = cuerpo.read(&mut buf).map_err(|e| format!("{url}: {e}"))?;
            if n == 0 {
                break;
            }
            f.write_all(&buf[..n]).map_err(|e| format!("{}: {e}", tmp.display()))?;
            hechos += n as u64;
            avance(hechos, total);
        }
        if total.is_some_and(|t| t != hechos) {
            return Err(format!("{url}: descarga incompleta ({hechos} de {} bytes)", total.unwrap_or(0)));
        }
        f.sync_all().map_err(|e| e.to_string())?;
        drop(f);
        std::fs::rename(&tmp, destino).map_err(|e| format!("{}: {e}", destino.display()))
    })();
    if r.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    r
}

/// Porcentaje para el registro de «Actualizar» (lo lee `estilo::avance`).
pub fn linea_avance(hechos: u64, total: Option<u64>) -> Option<String> {
    total.filter(|&t| t > 0).map(|t| format!("{:.1}%", hechos as f64 * 100.0 / t as f64))
}

#[cfg(test)]
mod tests {
    #[test]
    fn descarga_real() {
        // Sin red no se puede: solo con DESCARGA_RED=1.
        if std::env::var_os("DESCARGA_RED").is_none() {
            return;
        }
        let t = super::texto("https://api.github.com/repos/rust-lang/rust/releases/latest", Some("application/vnd.github+json")).unwrap();
        assert!(t.contains("\"tag_name\""));
        let d = std::env::temp_dir().join(format!("descarga-{}.txt", std::process::id()));
        let mut ultimo = (0, None);
        super::a_archivo("https://raw.githubusercontent.com/rust-lang/rust/master/README.md", &d, &mut |h, t| ultimo = (h, t)).unwrap();
        assert_eq!(std::fs::metadata(&d).unwrap().len(), ultimo.0);
        let _ = std::fs::remove_file(d);
        let e = super::texto("https://github.com/no-existe-de-verdad-xyz/nada/zzz", None).unwrap_err();
        assert!(e.contains("404"), "{e}");
    }
}
