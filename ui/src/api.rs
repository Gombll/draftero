//! Puente con el escritorio. Se pasa por JSON de texto porque los mapas con
//! claves numéricas del catálogo no sobreviven a la conversión directa.
use serde::{de::DeserializeOwned, Serialize};
use wasm_bindgen::prelude::*;

#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(js_namespace = ["window", "__TAURI__", "core"], js_name = invoke, catch)]
    async fn tauri_invoke(cmd: &str, args: JsValue) -> Result<JsValue, JsValue>;
    #[wasm_bindgen(js_namespace = ["window", "__TAURI__", "event"], js_name = listen, catch)]
    async fn tauri_listen(name: &str, f: &Closure<dyn FnMut(JsValue)>) -> Result<JsValue, JsValue>;
}

fn from_js<T: DeserializeOwned>(v: &JsValue) -> Result<T, String> {
    let text = js_sys::JSON::stringify(v).ok().and_then(|s| s.as_string()).unwrap_or_else(|| "null".into());
    serde_json::from_str(&text).map_err(|e| e.to_string())
}

pub async fn call<T: DeserializeOwned>(cmd: &str, args: impl Serialize) -> Result<T, String> {
    let text = serde_json::to_string(&args).map_err(|e| e.to_string())?;
    let args = js_sys::JSON::parse(&text).map_err(|_| "argumentos no válidos")?;
    match tauri_invoke(cmd, args).await {
        Ok(v) => from_js(&v),
        Err(e) => Err(e.as_string().unwrap_or_else(|| "La app no respondió".into())),
    }
}

/// Escucha durante toda la vida de la ventana.
pub fn listen<T: DeserializeOwned + 'static>(name: &'static str, f: impl FnMut(T) + 'static) {
    wasm_bindgen_futures::spawn_local(listening(name, f));
}

/// Termina cuando la suscripción ya está activa: lo anterior no se recibe.
pub async fn listening<T: DeserializeOwned + 'static>(name: &'static str, mut f: impl FnMut(T) + 'static) {
    let c = Closure::new(move |e: JsValue| {
        if let Ok(p) = js_sys::Reflect::get(&e, &"payload".into()) {
            if let Ok(v) = from_js(&p) {
                f(v);
            }
        }
    });
    let _ = tauri_listen(name, &c).await;
    c.forget();
}
