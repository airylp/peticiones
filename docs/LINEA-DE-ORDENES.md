# peticiones desde la línea de órdenes

Crear peticiones, ver lo que enviarían y mostrarlas en la ventana abierta, sin tocar la interfaz.
Sirve para scripts y para asistentes o agentes (como Claude).

- Las órdenes imprimen texto simple: **una línea por resultado, campos separados por tabulador**
  (en las tablas, `⇥` = tabulador).
- **Códigos de salida:** `0` bien · `1` error · `2` uso incorrecto (falta un dato, no existe el
  espacio o el archivo). Los errores van a la salida de error con una pista de qué falta.
- `peticiones --ayuda` muestra el resumen.

## Órdenes

| Orden | Qué hace | Imprime |
|---|---|---|
| `peticiones --espacios` | Espacios abiertos en la app | `nombre⇥carpeta` por espacio |
| `peticiones --crear --espacio E --nombre N --url U [opciones]` | Crea una petición | `creada⇥ruta` |
| `peticiones --vista RUTA` | Lo que **se enviaría**: método, URL, cabeceras y cuerpo con variables, secretos y `{{$base64(…)}}` ya resueltos (no envía nada) | Petición HTTP en texto; las variables sin valor, como aviso en la salida de error |
| `peticiones --ver RUTA` | La petición tal como está guardada | Su archivo TOML |
| `peticiones --abrir RUTA` | La abre en la ventana abierta | `abierta en la ventana` o `peticiones no está abierto: se abrirá al abrirlo` |
| `peticiones --carpeta-datos` | Dónde guarda ajustes, secretos y tokens | La ruta |

`--espacio` acepta el nombre del espacio (sin importar mayúsculas, espacios ni acentos:
`facturacion` encuentra «Facturación») o su carpeta.

### `--crear`

```
peticiones --crear --espacio facturacion --nombre "Alta factura" --metodo POST \
  --url "{{base}}/facturas" --cabecera "X-Folio: {{folio}}" \
  --cuerpo '{"documento": "{{$base64(xml)}}"}' --texto xml=@factura.xml \
  --carpeta Altas --abrir
```

| Opción | Para qué |
|---|---|
| `--espacio E` | Espacio donde se guarda (obligatorio; `--espacios` lista los que hay) |
| `--nombre N` | Nombre de la petición (obligatorio; también es el nombre del archivo) |
| `--url U` | URL (obligatoria); puede llevar `{{variables}}` |
| `--metodo M` | `GET` (por defecto), `POST`, `PUT`, `PATCH`, `DELETE`, `HEAD`, `OPTIONS` u otro |
| `--cabecera "Nombre: valor"` | Cabecera (se puede repetir) |
| `--param clave=valor` | Parámetro de la URL (se puede repetir) |
| `--cuerpo TEXTO` o `--cuerpo @archivo` | Cuerpo; con `@` se lee de un archivo |
| `--tipo T` | Tipo de cuerpo: `json`, `xml`, `texto`, `formulario`, `soap11`, `soap12`. Sin él se deduce: `{`/`[` = JSON, `<` = XML |
| `--campo clave=valor` | Campo de formulario (se puede repetir; el tipo pasa a `formulario`) |
| `--soapaction ACCION` | SOAPAction (SOAP 1.1 y 1.2) |
| `--texto nombre=TEXTO` o `--texto nombre=@archivo` | Texto con nombre de la petición (pestaña «Textos»), p. ej. un XML que el cuerpo usa como `{{$base64(nombre)}}` (se puede repetir) |
| `--carpeta SUB` | Subcarpeta dentro del espacio (se crea si no existe) |
| `--abrir` | Además, abrirla en la ventana |

Si ya hay un archivo con ese nombre, no lo pisa: guarda «Nombre (2).toml».

## Variables

En la URL, las cabeceras, el cuerpo y los textos:

| Escribe | Se envía |
|---|---|
| `{{nombre}}` | El valor de la variable del entorno elegido o del espacio (las secretas salen de este equipo), o el texto de la petición con ese nombre |
| `{{$base64(nombre)}}` | Ese valor (con sus propias variables ya puestas) en Base64 |
| `{{$base64url(nombre)}}` | Igual, en Base64 para URL (sin `=`) |
| `{{$uuid}}`, `{{$timestamp}}`, `{{$isoTimestamp}}` | Un UUID nuevo, la hora en segundos Unix o en ISO 8601 |

Usa `--vista` para ver el resultado antes de enviar.

## La ventana abierta

La petición creada aparece en el árbol del espacio. Con `--abrir` (o `--crear … --abrir`) la ventana
la abre en una pestaña, despliega su carpeta y, si tiene cuerpo, muestra esa pestaña.

Por dentro, la orden se deja en `<datos>/ordenes/` (`peticiones --carpeta-datos` dice dónde) y la
ventana la recoge cada segundo; si peticiones está cerrado, se aplica al abrirlo.

## Guía para agentes

1. **Mira los espacios:** `peticiones --espacios`.
2. **Crea:** `peticiones --crear --espacio … --nombre … --url … [--cuerpo @archivo]`. Lee la ruta de
   la línea `creada⇥ruta` (puede llevar espacios: úsala entre comillas).
3. **Comprueba:** `peticiones --vista "RUTA"`. Revisa la salida de error: si avisa de variables sin
   valor, hay que darlas de alta en el espacio (o pedirlas a la persona).
4. **Muéstrasela a la persona:** `peticiones --abrir "RUTA"`. Enviar es cosa suya, con el botón
   «Enviar» (la línea de órdenes no envía peticiones).

Reglas:

- No escribas contraseñas ni tokens en la petición: usa variables `{{…}}` (las secretas se guardan
  solo en el equipo) y la autenticación del espacio.
- Comprueba el código de salida de cada orden.
- Para cambiar una petición existente, edita su archivo TOML (formato abajo). Si ya está abierta en
  una pestaña, la persona debe cerrarla y volver a abrirla para ver el cambio.

## Formato de una petición (`.toml`)

```toml
nombre = "Alta factura"
metodo = "POST"
url = "{{base}}/facturas"

[[cabeceras]]
nombre = "X-Folio"
valor = "{{folio}}"

[cuerpo]
tipo = "json"          # ninguno, json, xml, texto, formulario, soap11, soap12
texto = """
{"documento": "{{$base64(xml)}}"}"""

[[textos]]
nombre = "xml"
texto = """
<factura folio="{{folio}}"><total>99.50</total></factura>"""

[auth]
tipo = "heredar"       # heredar, ninguna, basica, bearer, apikey, digest, oauth2
```

- Parámetros: `[[parametros]]` con `nombre` y `valor`. Campos de formulario: `[[cuerpo.campos]]`.
  Una fila desactivada lleva `activo = false`.
- Autenticación: `basica`/`digest` con `usuario` y `clave`; `bearer` con `token`; `apikey` con
  `nombre`, `valor` y `en = "cabecera"` o `"query"`; `oauth2` con `flujo` (`client_credentials` o
  `authorization_code`), `url_token`, `url_autorizacion`, `client_id`, `client_secret`, `alcance`.
  Pon los secretos como `{{variables}}`.
- El espacio es la carpeta con `espacio.toml` (nombre, variables, entornos, autenticación y
  cabeceras comunes); cada petición es un `.toml` dentro (con subcarpetas si quieres).
