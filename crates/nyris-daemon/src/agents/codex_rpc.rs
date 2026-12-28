//! Client du serveur d'app de Codex (J6b, spec §5.5) : `codex app-server --listen stdio://`, JSON-RPC ligne par
//! ligne sur l'entrée et la sortie standard, sans le champ `jsonrpc` (comme la TUI de Codex).
//!
//! Lancé dans le dossier de Codex, `CODEX_HOME` posé seulement s'il venait de l'environnement du démon (Codex
//! canonise un `CODEX_HOME` posé : ses clés d'approbation ne seraient plus celles du Codex de l'utilisateur
//! derrière un `~/.codex` en lien), sans variable `NYRIS_*`, erreurs jetées ; jamais `--no-daemon` (drapeau de
//! la TUI seulement : ce serveur est déjà propre à Nyris). Poignée de main : `initialize` puis la
//! notification `initialized`. Arrêté (`kill`) à la destruction : aucun appel réseau n'est en jeu.
//!
//! Noms des méthodes et des champs lus dans le code publié de Codex (Apache-2.0,
//! github.com/openai/codex, `codex-rs/app-server-protocol/src/protocol/v2/`, `codex-rs/app-server/src/
//! error_code.rs`). J6d le reprend pour les limites d'usage.

use std::path::Path;
use std::process::Stdio;
use std::time::Duration;

use nyris_protocol::v1;
use serde_json::{Value, json};
use tokio::io::{AsyncBufRead, AsyncBufReadExt as _, AsyncWriteExt as _, BufReader};
use tokio::process::{Child, ChildStdin, ChildStdout};

use crate::projects;

/// Ligne la plus longue gardée du serveur d'app (1 Mio) ; au-delà, elle est sautée sans être gardée.
const MAX_LINE: usize = 1 << 20;

/// Délai d'une réponse.
pub(crate) const TIMEOUT: Duration = Duration::from_secs(10);
/// Méthode inconnue du serveur (Codex trop ancien) : `METHOD_NOT_FOUND_ERROR_CODE` de Codex.
pub(crate) const METHOD_NOT_FOUND: i64 = -32601;
/// Requête refusée : `INVALID_REQUEST_ERROR_CODE` de Codex (conflit de version d'une écriture compris).
pub(crate) const INVALID_REQUEST: i64 = -32600;
/// Aucune réponse : délai dépassé, sortie fermée, écriture impossible (jamais un code de Codex).
pub(crate) const NO_ANSWER: i64 = 0;

/// Erreur d'un appel : celle du serveur (`code`, `message`, `data`), ou `NO_ANSWER`.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct RpcError {
    pub code: i64,
    pub message: String,
    pub data: Option<Value>,
}

impl RpcError {
    fn no_answer(message: impl Into<String>) -> RpcError {
        RpcError {
            code: NO_ANSWER,
            message: message.into(),
            data: None,
        }
    }
}

/// Serveur d'app de Codex lancé par Nyris.
pub(crate) struct CodexRpc {
    _child: Child,
    stdin: ChildStdin,
    lines: BufReader<ChildStdout>,
    next_id: u64,
}

/// `codex_app_server_failed`, avec `what`.
pub(crate) fn failed(what: impl std::fmt::Display) -> v1::Error {
    projects::err(
        "codex_app_server_failed",
        format!("serveur d'app de Codex : {what}"),
    )
}

impl CodexRpc {
    /// Lance `codex app-server --listen stdio://` dans `codex_home` (qui doit exister), `CODEX_HOME` posé
    /// seulement si `set_home`, et fait la poignée de main. Échec du lancement ou de `initialize` :
    /// `codex_app_server_failed`.
    pub(crate) async fn spawn(
        codex: &Path,
        codex_home: &Path,
        set_home: bool,
    ) -> Result<CodexRpc, v1::Error> {
        let mut cmd = tokio::process::Command::new(codex);
        cmd.args(["app-server", "--listen", "stdio://"])
            .current_dir(codex_home)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .kill_on_drop(true);
        if set_home {
            cmd.env("CODEX_HOME", codex_home);
        } else {
            cmd.env_remove("CODEX_HOME");
        }
        super::token::scrub_nyris_env_tokio(&mut cmd);
        let mut child = cmd
            .spawn()
            .map_err(|e| failed(format_args!("{} non lancé ({e})", codex.display())))?;
        let (Some(stdin), Some(stdout)) = (child.stdin.take(), child.stdout.take()) else {
            return Err(failed("entrée ou sortie absente"));
        };
        let mut rpc = CodexRpc {
            _child: child,
            stdin,
            lines: BufReader::new(stdout),
            next_id: 1,
        };
        let info = json!({
            "clientInfo": { "name": "nyris", "title": "Nyris", "version": env!("CARGO_PKG_VERSION") }
        });
        rpc.call("initialize", info)
            .await
            .map_err(|e| failed(format_args!("initialize : {}", e.message)))?;
        rpc.send(&json!({ "method": "initialized" }))
            .await
            .map_err(|e| failed(format_args!("initialized : {}", e.message)))?;
        Ok(rpc)
    }

    async fn send(&mut self, message: &Value) -> Result<(), RpcError> {
        let mut line = message.to_string();
        line.push('\n');
        let write = async {
            self.stdin.write_all(line.as_bytes()).await?;
            self.stdin.flush().await
        };
        match tokio::time::timeout(TIMEOUT, write).await {
            Ok(Ok(())) => Ok(()),
            Ok(Err(e)) => Err(RpcError::no_answer(format!("écriture impossible : {e}"))),
            Err(_) => Err(RpcError::no_answer("écriture bloquée")),
        }
    }

    /// Appelle `method` et attend sa réponse (10 s au plus). Les lignes qui ne sont pas la réponse
    /// (notifications, requêtes du serveur, texte) sont ignorées.
    pub(crate) async fn call(&mut self, method: &str, params: Value) -> Result<Value, RpcError> {
        let id = self.next_id;
        self.next_id += 1;
        self.send(&json!({ "id": id, "method": method, "params": params }))
            .await?;
        let lines = &mut self.lines;
        let answer = async {
            loop {
                let line = match next_line(lines, MAX_LINE).await {
                    Ok(Some(Some(line))) => line,
                    // Trop longue : sautée, comme une ligne illisible.
                    Ok(Some(None)) => continue,
                    Ok(None) => return Err(RpcError::no_answer("sortie fermée")),
                    Err(e) => return Err(RpcError::no_answer(format!("lecture : {e}"))),
                };
                let Ok(msg) = serde_json::from_str::<Value>(&line) else {
                    continue;
                };
                // Requête du serveur (elle a aussi un `id`) ou réponse à un autre appel : ignorée.
                if msg.get("method").is_some() || msg["id"].as_u64() != Some(id) {
                    continue;
                }
                if let Some(error) = msg.get("error") {
                    return Err(RpcError {
                        code: error["code"].as_i64().unwrap_or(NO_ANSWER),
                        message: error["message"].as_str().unwrap_or_default().to_owned(),
                        data: error.get("data").cloned(),
                    });
                }
                return Ok(msg.get("result").cloned().unwrap_or(Value::Null));
            }
        };
        match tokio::time::timeout(TIMEOUT, answer).await {
            Ok(r) => r,
            Err(_) => Err(RpcError::no_answer(format!(
                "{method} : aucune réponse en {} s",
                TIMEOUT.as_secs()
            ))),
        }
    }
}

/// Ligne suivante de `r`, sans sa fin de ligne ; `None` à la fin du flux ; `Some(None)` pour une ligne de
/// plus de `max` octets, lue jusqu'au bout sans être gardée (la mémoire reste bornée).
async fn next_line<R: AsyncBufRead + Unpin>(
    r: &mut R,
    max: usize,
) -> std::io::Result<Option<Option<String>>> {
    let mut buf: Vec<u8> = Vec::new();
    let mut too_long = false;
    loop {
        let chunk = r.fill_buf().await?;
        if chunk.is_empty() {
            if buf.is_empty() && !too_long {
                return Ok(None);
            }
            break;
        }
        let end = chunk.iter().position(|&b| b == b'\n');
        let part = &chunk[..end.unwrap_or(chunk.len())];
        if !too_long {
            if buf.len() + part.len() > max {
                too_long = true;
                buf = Vec::new();
            } else {
                buf.extend_from_slice(part);
            }
        }
        let used = end.map_or(chunk.len(), |i| i + 1);
        r.consume(used);
        if end.is_some() {
            break;
        }
    }
    if too_long {
        return Ok(Some(None));
    }
    if buf.last() == Some(&b'\r') {
        buf.pop();
    }
    Ok(Some(Some(String::from_utf8_lossy(&buf).into_owned())))
}

#[cfg(test)]
mod line_tests {
    use super::*;

    /// Lignes bornées : une ligne trop longue est sautée (`Some(None)`), les suivantes lues ; fin de flux
    /// sans fin de ligne : la dernière ligne, puis `None`.
    #[tokio::test]
    async fn long_lines_skipped() {
        let input = format!("court\r\n{}\nsuite\nfin", "x".repeat(40));
        let mut r: &[u8] = input.as_bytes();
        let mut got = Vec::new();
        while let Some(line) = next_line(&mut r, 16).await.unwrap() {
            got.push(line);
        }
        let want = [Some("court"), None, Some("suite"), Some("fin")].map(|l| l.map(str::to_owned));
        assert_eq!(got, want);
    }
}

#[cfg(all(test, unix))]
mod tests {
    use std::os::unix::fs::PermissionsExt;

    use super::*;

    /// Faux serveur : lit une ligne, répond selon `method` (`id` recopié). `initialize` note
    /// `CODEX_HOME`, son dossier courant, ses arguments et `NYRIS_AGENT_INTEGRATIONS` dans `<dossier>/seen`.
    const FAKE: &str = r#"#!/bin/sh
dir=$(dirname "$0")
while IFS= read -r line; do
  id=$(printf '%s\n' "$line" | sed -n 's/.*"id":\([0-9]*\).*/\1/p')
  method=$(printf '%s\n' "$line" | sed -n 's/.*"method":"\([^"]*\)".*/\1/p')
  printf '%s\n' "$line" >> "$dir/requests"
  case "$method" in
    initialize)
      printf '%s|%s|%s|%s\n' "${CODEX_HOME-sans}" "$(pwd)" "$*" "${NYRIS_AGENT_INTEGRATIONS-absente}" > "$dir/seen"
      echo 'texte qui n est pas du JSON'
      printf '{"method":"note","params":{}}\n'
      printf '{"id":%s,"result":{"userAgent":"faux"}}\n' "$id" ;;
    initialized) ;;
    echo) printf '{"id":%s,"result":{"ok":true}}\n' "$id" ;;
    missing) printf '{"id":%s,"error":{"code":-32601,"message":"inconnue"}}\n' "$id" ;;
    conflict) printf '{"id":%s,"error":{"code":-32600,"message":"modifié","data":{"config_write_error_code":"configVersionConflict"}}}\n' "$id" ;;
    quit) exit 0 ;;
  esac
done
"#;

    fn fake(dir: &Path) -> std::path::PathBuf {
        let path = dir.join("codex");
        std::fs::write(&path, FAKE).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
        path
    }

    #[tokio::test]
    async fn handshake_then_call() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().join("codex-home");
        std::fs::create_dir(&home).unwrap();
        // `NYRIS_AGENT_INTEGRATIONS` est posée par cargo (`.cargo/config.toml`) : jamais transmise.
        let mut rpc = CodexRpc::spawn(&fake(dir.path()), &home, true)
            .await
            .unwrap();
        let r = rpc.call("echo", json!({ "x": 1 })).await.unwrap();
        assert_eq!(r, json!({ "ok": true }));
        let seen = std::fs::read_to_string(dir.path().join("seen")).unwrap();
        assert_eq!(
            seen.trim_end(),
            format!(
                "{}|{}|app-server --listen stdio://|absente",
                home.display(),
                dunce::canonicalize(&home).unwrap().display()
            )
        );
        let requests: Vec<Value> = std::fs::read_to_string(dir.path().join("requests"))
            .unwrap()
            .lines()
            .map(|l| serde_json::from_str(l).unwrap())
            .collect();
        assert_eq!(requests[0]["method"], "initialize");
        assert_eq!(requests[0]["params"]["clientInfo"]["name"], "nyris");
        assert_eq!(requests[0]["params"]["clientInfo"]["title"], "Nyris");
        assert_eq!(requests[1], json!({ "method": "initialized" }));
        assert_eq!(requests[2]["method"], "echo");
        assert_eq!(requests[2]["params"], json!({ "x": 1 }));
    }

    #[tokio::test]
    async fn error_code_surfaces() {
        let dir = tempfile::tempdir().unwrap();
        let mut rpc = CodexRpc::spawn(&fake(dir.path()), dir.path(), false)
            .await
            .unwrap();
        // `CODEX_HOME` venu de `HOME` : jamais posé (Codex le canoniserait).
        let seen = std::fs::read_to_string(dir.path().join("seen")).unwrap();
        assert!(seen.starts_with("sans|"), "{seen}");
        let e = rpc.call("missing", json!({})).await.unwrap_err();
        assert_eq!((e.code, e.message.as_str()), (METHOD_NOT_FOUND, "inconnue"));
        let e = rpc.call("conflict", json!({})).await.unwrap_err();
        assert_eq!(e.code, INVALID_REQUEST);
        assert_eq!(
            e.data,
            Some(json!({ "config_write_error_code": "configVersionConflict" }))
        );
        // Serveur parti : aucune réponse, sans attendre le délai.
        let e = rpc.call("quit", json!({})).await.unwrap_err();
        assert_eq!(e.code, NO_ANSWER);
        // Binaire absent : `codex_app_server_failed`.
        let Err(e) = CodexRpc::spawn(&dir.path().join("absent"), dir.path(), true).await else {
            panic!("lancé")
        };
        assert_eq!(e.code, "codex_app_server_failed");
    }

    /// Délai dépassé (le faux renvoie chaque requête telle quelle, jamais de réponse) : `NO_ANSWER`, horloge
    /// de tokio en pause (aucune attente réelle).
    #[tokio::test(start_paused = true)]
    async fn silent_server_times_out() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("codex");
        std::fs::write(&path, "#!/bin/sh\nexec cat\n").unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
        let Err(e) = CodexRpc::spawn(&path, dir.path(), true).await else {
            panic!("poignée de main sans réponse")
        };
        assert_eq!(e.code, "codex_app_server_failed");
        assert!(e.message.contains("aucune réponse"), "{}", e.message);
    }
}
