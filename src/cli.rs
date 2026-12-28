//! Línea de órdenes para crear, ver y abrir peticiones en la ventana abierta
//! (para una persona, un script o Claude). La ventana recoge las órdenes de
//! `ordenes` cada segundo.

use crate::model::{Body, BodyKind, Fragment, Pair, Request};
use crate::store;
use std::path::{Path, PathBuf};

pub const AYUDA: &str = "peticiones: cliente HTTP/SOAP.

Uso:
  peticiones                  abre la interfaz
  peticiones --espacios       espacios abiertos (nombre y carpeta)
  peticiones --crear --espacio NOMBRE|CARPETA --nombre N --url URL
                [--metodo GET|POST|…] [--cabecera \"Nombre: valor\"]… [--param k=v]…
                [--tipo json|xml|texto|formulario|soap11|soap12]
                [--cuerpo TEXTO|@archivo] [--campo k=v]… [--texto nombre=TEXTO|@archivo]…
                [--carpeta SUBCARPETA] [--abrir]
                              crea una petición en el espacio (la ventana abierta la ve;
                              con --abrir la abre en una pestaña). Imprime su ruta
  peticiones --ver RUTA       la petición tal como está guardada (TOML)
  peticiones --vista RUTA     lo que se enviaría: URL, cabeceras y cuerpo con las
                              variables, secretos y {{$base64(…)}} ya resueltos
  peticiones --abrir RUTA     la abre en la ventana abierta (o al abrir peticiones)
  peticiones --carpeta-datos  dónde guarda ajustes, secretos y tokens

Salida: 0 bien, 1 error, 2 uso incorrecto. Guía completa (también para agentes):
https://github.com/airylp/peticiones/blob/main/docs/LINEA-DE-ORDENES.md";

fn opt(args: &[String], name: &str) -> Option<String> {
    args.iter().rposition(|a| a == name).and_then(|i| args.get(i + 1)).cloned()
}

fn opts(args: &[String], name: &str) -> Vec<String> {
    args.windows(2).filter(|w| w[0] == name).map(|w| w[1].clone()).collect()
}

/// `@archivo` = su contenido; si no, el texto tal cual.
fn value(v: &str) -> Result<String, String> {
    match v.strip_prefix('@') {
        Some(f) => std::fs::read_to_string(f).map_err(|e| format!("{f}: {e}")),
        None => Ok(v.to_string()),
    }
}

/// Para buscar sin importar mayúsculas, espacios, guiones ni acentos.
fn loose(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            'á' | 'Á' => 'a',
            'é' | 'É' => 'e',
            'í' | 'Í' => 'i',
            'ó' | 'Ó' => 'o',
            'ú' | 'Ú' | 'ü' | 'Ü' => 'u',
            'ñ' | 'Ñ' => 'n',
            c => c,
        })
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

/// Espacios de la sesión: (nombre, carpeta).
fn spaces() -> Vec<(String, PathBuf)> {
    store::load_session()
        .spaces
        .into_iter()
        .map(|s| (store::load_space_file(&s.path).map(|f| f.name).unwrap_or_default(), s.path))
        .collect()
}

/// Espacio por nombre (sin importar mayúsculas ni espacios) o por carpeta.
fn find_space(q: &str) -> Option<PathBuf> {
    let p = PathBuf::from(q);
    if p.join(store::SPACE_FILE).is_file() {
        return Some(p);
    }
    spaces().into_iter().find(|(n, d)| loose(n) == loose(q) || d.file_name().is_some_and(|f| loose(&f.to_string_lossy()) == loose(q))).map(|(_, d)| d)
}

/// Deja la orden «abrir» para la ventana.
fn open(path: &Path) -> i32 {
    let Some(dir) = store::config_dir().map(|c| crate::ordenes::carpeta(&c)) else {
        eprintln!("sin carpeta de configuración");
        return 1;
    };
    let path = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    match crate::ordenes::enviar(&dir, &[("abrir", &path.display().to_string())]) {
        Ok(_) if crate::ordenes::hay_ventana(&dir) => {
            println!("abierta en la ventana");
            0
        }
        Ok(_) => {
            println!("peticiones no está abierto: se abrirá al abrirlo");
            0
        }
        Err(e) => {
            eprintln!("no se pudo dejar la orden: {e}");
            1
        }
    }
}

fn kind(s: &str) -> Option<BodyKind> {
    Some(match s.to_lowercase().as_str() {
        "json" => BodyKind::Json,
        "xml" => BodyKind::Xml,
        "texto" | "text" => BodyKind::Text,
        "formulario" | "form" => BodyKind::Form,
        "soap11" | "soap" => BodyKind::Soap11,
        "soap12" => BodyKind::Soap12,
        "ninguno" | "none" => BodyKind::None,
        _ => return None,
    })
}

/// Nombre de archivo para la petición (sin caracteres problemáticos ni pisar otra).
fn free_path(dir: &Path, name: &str) -> PathBuf {
    let base: String = name.chars().map(|c| if "/\\:*?\"<>|".contains(c) { '-' } else { c }).collect::<String>().trim().to_string();
    let base = if base.is_empty() { "Petición".to_string() } else { base };
    let mut p = dir.join(format!("{base}.toml"));
    let mut n = 2;
    while p.exists() {
        p = dir.join(format!("{base} ({n}).toml"));
        n += 1;
    }
    p
}

fn create(args: &[String]) -> Result<i32, String> {
    let space_q = opt(args, "--espacio").ok_or("falta --espacio (mira «peticiones --espacios»)")?;
    let dir = find_space(&space_q).ok_or_else(|| format!("no hay ningún espacio «{space_q}» (mira «peticiones --espacios»)"))?;
    let name = opt(args, "--nombre").ok_or("falta --nombre")?;
    let url = opt(args, "--url").ok_or("falta --url")?;
    let mut r = Request { name: name.clone(), url, ..Default::default() };
    if let Some(m) = opt(args, "--metodo") {
        r.method = m.trim().to_ascii_uppercase();
    }
    for h in opts(args, "--cabecera") {
        let (k, v) = h.split_once(':').ok_or_else(|| format!("cabecera sin «:»: {h}"))?;
        r.headers.push(Pair::new(k.trim(), v.trim()));
    }
    for p in opts(args, "--param") {
        let (k, v) = p.split_once('=').ok_or_else(|| format!("parámetro sin «=»: {p}"))?;
        r.params.push(Pair::new(k.trim(), v.trim()));
    }
    let text = opt(args, "--cuerpo").map(|c| value(&c)).transpose()?;
    let fields: Vec<String> = opts(args, "--campo");
    let k = match opt(args, "--tipo") {
        Some(t) => kind(&t).ok_or_else(|| format!("tipo desconocido: {t}"))?,
        None if !fields.is_empty() => BodyKind::Form,
        None => match text.as_deref().map(str::trim_start) {
            Some(t) if t.starts_with('{') || t.starts_with('[') => BodyKind::Json,
            Some(t) if t.starts_with('<') => BodyKind::Xml,
            Some(_) => BodyKind::Text,
            None => BodyKind::None,
        },
    };
    r.body = Body { kind: k, text: text.unwrap_or_default(), ..Default::default() };
    for f in fields {
        let (a, b) = f.split_once('=').ok_or_else(|| format!("campo sin «=»: {f}"))?;
        r.body.fields.push(Pair::new(a.trim(), b.trim()));
    }
    if let Some(a) = opt(args, "--soapaction") {
        r.body.soap_action = a;
    }
    for t in opts(args, "--texto") {
        let (n, v) = t.split_once('=').ok_or_else(|| format!("texto sin «=»: {t} (usa nombre=TEXTO o nombre=@archivo)"))?;
        r.texts.push(Fragment { name: n.trim().to_string(), text: value(v)? });
    }
    let folder = opt(args, "--carpeta").map_or_else(|| dir.clone(), |c| dir.join(c));
    std::fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
    let path = free_path(&folder, &name);
    store::save_request(&path, &r).map_err(|e| e.to_string())?;
    println!("creada\t{}", path.display());
    Ok(if args.iter().any(|a| a == "--abrir") { open(&path) } else { 0 })
}

/// Lo que se enviaría (como la pestaña «Vista previa»).
fn preview(path: &Path) -> Result<i32, String> {
    let req = store::load_request(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let dir = path.ancestors().skip(1).find(|d| d.join(store::SPACE_FILE).is_file()).ok_or("la petición no está dentro de un espacio")?;
    let file = store::load_space_file(dir).map_err(|e| e.to_string())?;
    let secrets = store::load_secrets(&file.id);
    let canon = std::fs::canonicalize(dir).unwrap_or_else(|_| dir.to_path_buf());
    let env = store::load_session().spaces.into_iter().find(|s| std::fs::canonicalize(&s.path).unwrap_or_else(|_| s.path.clone()) == canon).and_then(|s| s.env);
    let scope = crate::vars::Scope::new(&file, env.as_deref(), &secrets);
    let p = crate::http::prepare(&req, &file, &scope);
    println!("{} {}", p.method, p.url);
    for (k, v) in &p.headers {
        println!("{k}: {v}");
    }
    if !p.body.is_empty() {
        println!();
        println!("{}", String::from_utf8_lossy(&p.body));
    }
    if !p.missing.is_empty() {
        eprintln!("aviso: variables sin valor: {}", p.missing.join(", "));
    }
    Ok(0)
}

/// Atiende la línea de órdenes; `None` = abrir la interfaz.
pub fn run(args: &[String]) -> Option<i32> {
    let r: Result<i32, String> = match args.first().map(String::as_str) {
        None => return None,
        Some("--ayuda" | "--help" | "-h") => {
            println!("{AYUDA}");
            Ok(0)
        }
        Some("--espacios") => {
            for (n, d) in spaces() {
                println!("{n}\t{}", d.display());
            }
            Ok(0)
        }
        Some("--crear") => create(&args[1..]),
        Some("--ver") => match args.get(1) {
            Some(p) => std::fs::read_to_string(p).map(|t| {
                print!("{t}");
                0
            }).map_err(|e| format!("{p}: {e}")),
            None => Err("falta la ruta".into()),
        },
        Some("--vista") => match args.get(1) {
            Some(p) => preview(Path::new(p)),
            None => Err("falta la ruta".into()),
        },
        Some("--abrir") => match args.get(1) {
            Some(p) if Path::new(p).is_file() => Ok(open(Path::new(p))),
            Some(p) => Err(format!("no existe {p}")),
            None => Err("falta la ruta".into()),
        },
        Some(_) => return None,
    };
    Some(match r {
        Ok(c) => c,
        Err(e) => {
            eprintln!("{e}\n(ayuda: peticiones --ayuda)");
            2
        }
    })
}
