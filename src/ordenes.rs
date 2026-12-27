//! Órdenes para la ventana abierta desde la línea de órdenes (una persona, un
//! script o Claude): `app --crear … --abrir` deja un archivo en `<config>/ordenes/`
//! y la ventana, que mira esa carpeta cada segundo, lo ejecuta y lo borra. Si la
//! app no está abierta, la orden espera y se ejecuta al abrirla.
//!
//! Formato: una línea `clave=valor` por dato (saltos de línea como `\n`).
//! La ventana deja `vivo` (su PID) y lo renueva: así la línea de órdenes sabe si
//! hay una abierta.

use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

/// Carpeta de órdenes dentro de la configuración de la app.
pub fn carpeta(config: &Path) -> PathBuf {
    config.join("ordenes")
}

fn esc(s: &str) -> String {
    s.replace('\\', "\\\\").replace('\n', "\\n").replace('\r', "\\r")
}

fn unesc(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut it = s.chars();
    while let Some(c) = it.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match it.next() {
            Some('n') => out.push('\n'),
            Some('r') => out.push('\r'),
            Some(o) => out.push(o),
            None => out.push('\\'),
        }
    }
    out
}

/// Deja una orden (escritura atómica: la ventana nunca lee una a medias).
pub fn enviar(dir: &Path, orden: &[(&str, &str)]) -> io::Result<PathBuf> {
    std::fs::create_dir_all(dir)?;
    let t = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).unwrap_or_default();
    let nombre = format!("{:020}-{}", t.as_nanos(), std::process::id());
    let tmp = dir.join(format!("{nombre}.tmp"));
    let fin = dir.join(format!("{nombre}.orden"));
    let texto: String = orden.iter().map(|(k, v)| format!("{k}={}\n", esc(v))).collect();
    std::fs::write(&tmp, texto)?;
    std::fs::rename(&tmp, &fin)?;
    Ok(fin)
}

/// Órdenes pendientes, en el orden en que llegaron; se borran al leerlas.
pub fn recoger(dir: &Path) -> Vec<Vec<(String, String)>> {
    let Ok(rd) = std::fs::read_dir(dir) else { return Vec::new() };
    let mut files: Vec<PathBuf> = rd.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e == "orden")).collect();
    files.sort();
    files
        .into_iter()
        .filter_map(|p| {
            let texto = std::fs::read_to_string(&p).ok();
            let _ = std::fs::remove_file(&p);
            let texto = texto?;
            Some(texto.lines().filter_map(|l| l.split_once('=')).map(|(k, v)| (k.trim().to_string(), unesc(v))).collect())
        })
        .collect()
}

/// La ventana avisa de que está abierta (llamar cada pocos segundos).
pub fn latido(dir: &Path) {
    let _ = std::fs::create_dir_all(dir);
    let _ = std::fs::write(dir.join("vivo"), std::process::id().to_string());
}

/// ¿Hay una ventana abierta? (su latido tiene menos de 6 segundos)
pub fn hay_ventana(dir: &Path) -> bool {
    std::fs::metadata(dir.join("vivo")).and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).is_some_and(|e| e < Duration::from_secs(6))
}

/// Al cerrar la ventana.
pub fn adios(dir: &Path) {
    let _ = std::fs::remove_file(dir.join("vivo"));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ida_y_vuelta() {
        let d = std::env::temp_dir().join(format!("ordenes-prueba-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        enviar(&d, &[("abrir", "uno")]).unwrap();
        enviar(&d, &[("abrir", "dos"), ("nota", "línea 1\nlínea \\2")]).unwrap();
        let o = recoger(&d);
        assert_eq!(o.len(), 2);
        assert_eq!(o[0], vec![("abrir".to_string(), "uno".to_string())]);
        assert_eq!(o[1][1].1, "línea 1\nlínea \\2");
        assert!(recoger(&d).is_empty());
        assert!(!hay_ventana(&d));
        latido(&d);
        assert!(hay_ventana(&d));
        adios(&d);
        assert!(!hay_ventana(&d));
        let _ = std::fs::remove_dir_all(&d);
    }
}
