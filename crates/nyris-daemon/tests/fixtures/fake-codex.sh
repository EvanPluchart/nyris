#!/bin/sh
# Faux `codex` des tests de Nyris : jamais un vrai Codex, aucun réseau. Seule `codex app-server --listen
# stdio://` existe : un serveur JSON-RPC ligne par ligne (sans `jsonrpc`, comme celui de Codex) qui répond à
# `initialize`, `config/read`, `hooks/list` et `config/batchWrite`, d'après les noms du code publié de Codex
# (Apache-2.0, `codex-rs/app-server-protocol/src/protocol/v2/`). Format des clés : `hook_key` de Codex.
#
# État sous STATE (posé par le test à la place du marqueur) :
#   requests   chaque requête reçue, telle quelle (sauf si FAKE_CODEX_NO_LOG est posée) ;
#   trust      approbations `clé<TAB>empreinte`, une par ligne (`hooks.state.<clé>.trusted_hash`) ;
#   projects   confiance des dossiers `chemin<TAB>niveau` (`projects.<chemin>.trust_level`) ;
#   version    version de la couche utilisateur (entier, `v<n>` dans les réponses) ;
#   bump-once  présent : la prochaine écriture trouve `config.toml` changé par un autre (conflit), puis effacé ;
#   old        présent : Codex trop ancien, `hooks/list` et `config/batchWrite` inconnus (-32601).
#
# Chemins, clés et commandes sont réémis tels quels, sans échappement JSON : ils viennent de dossiers
# temporaires des tests (aucun `"` ni `\`) ou sont des chaînes JSON brutes du fichier lu.
#
# L'empreinte d'un hook est calculée ici sur son événement, sa commande et `async` : indépendante de sa
# position, comme celle de Codex.
STATE=@STATE@

[ "$1" = app-server ] || exit 2
touch "$STATE/trust" "$STATE/projects"
[ -s "$STATE/version" ] || echo 1 > "$STATE/version"

# JSON (entrée) → une ligne `chemin<TAB>valeur brute` par valeur scalaire ; chemin en composants séparés
# par \034 (clés d'objet, index de tableau).
FLAT='
{ buf = buf $0 "\n" }
END {
  s = buf; d = 0; expect = 0
  while (s != "") {
    c = substr(s, 1, 1)
    if (c == " " || c == "\t" || c == "\r" || c == "\n" || c == ":") { s = substr(s, 2); continue }
    if (c == "{") { d++; t[d] = "o"; k[d] = ""; expect = 1; s = substr(s, 2); continue }
    if (c == "[") { d++; t[d] = "a"; k[d] = 0; s = substr(s, 2); continue }
    if (c == "}" || c == "]") { d--; s = substr(s, 2); continue }
    if (c == ",") { if (t[d] == "a") k[d]++; else expect = 1; s = substr(s, 2); continue }
    if (c == "\"") {
      if (!match(s, /^"([^"\\]|\\.)*"/)) exit 1
      tok = substr(s, 1, RLENGTH); s = substr(s, RLENGTH + 1)
      if (t[d] == "o" && expect) { k[d] = substr(tok, 2, length(tok) - 2); expect = 0; continue }
    } else {
      if (!match(s, /^[^],} \t\r\n]+/)) exit 1
      tok = substr(s, 1, RLENGTH); s = substr(s, RLENGTH + 1)
    }
    p = k[1]; for (i = 2; i <= d; i++) p = p "\034" k[i]
    print p "\t" tok
  }
}'

flat() { awk "$FLAT"; }
# Valeur brute de `chemin` dans la requête aplatie.
val() { awk -F '	' -v k="$1" '$1 == k { print $2; exit }' "$STATE/req"; }
reply() { printf '{"id":%s,"result":%s}\n' "$id" "$1"; }
missing() { printf '{"id":%s,"error":{"code":-32601,"message":"method not found"}}\n' "$id"; }

config_read() {
  state=$(awk -F '	' 'BEGIN { printf "{" } { printf "%s\"%s\":{\"trusted_hash\":\"%s\"}", (NR > 1 ? "," : ""), $1, $2 } END { printf "}" }' "$STATE/trust")
  projects=$(awk -F '	' 'BEGIN { printf "{" } { printf "%s\"%s\":{\"trust_level\":\"%s\"}", (NR > 1 ? "," : ""), $1, $2 } END { printf "}" }' "$STATE/projects")
  printf '{"config":{},"origins":{},"layers":[{"name":{"type":"user","file":"%s/config.toml","profile":null},"version":"v%s","config":{"hooks":{"state":%s},"projects":%s}}]}' \
    "$CODEX_HOME" "$(cat "$STATE/version")" "$state" "$projects"
}

hooks_list() {
  file="$CODEX_HOME/hooks.json"
  if [ -s "$file" ]; then flat < "$file"; fi | awk -F '	' -v file="$file" -v trustf="$STATE/trust" '
    function hashof(x,   i, v) {
      v = 7
      for (i = 1; i <= length(x); i++) v = (v * 31 + ord[substr(x, i, 1)]) % 16777213
      return sprintf("h%06x", v)
    }
    function snake(e,   out, i, c) {
      out = ""
      for (i = 1; i <= length(e); i++) {
        c = substr(e, i, 1)
        if (c ~ /[A-Z]/) { if (i > 1) out = out "_"; out = out tolower(c) } else out = out c
      }
      return out
    }
    BEGIN {
      for (i = 32; i < 127; i++) ord[sprintf("%c", i)] = i
      while ((getline l < trustf) > 0) { split(l, a, "\t"); tr[a[1]] = a[2] }
    }
    {
      n = split($1, p, "\034")
      if (n != 6 || p[1] != "hooks" || p[4] != "hooks") next
      id = p[2] SUBSEP p[3] SUBSEP p[5]
      if (p[6] == "command") { cmd[id] = $2; ev[id] = p[2]; g[id] = p[3]; h[id] = p[5]; order[++cnt] = id }
      if (p[6] == "async") as[id] = $2
    }
    END {
      printf "{\"data\":[{\"cwd\":\"%s\",\"hooks\":[", ENVIRON["CODEX_HOME"]
      for (i = 1; i <= cnt; i++) {
        id = order[i]
        key = file ":" snake(ev[id]) ":" g[id] ":" h[id]
        async = (as[id] == "true") ? "true" : "false"
        hash = hashof(ev[id] "|" cmd[id] "|" async)
        status = (key in tr) ? (tr[key] == hash ? "trusted" : "modified") : "untrusted"
        printf "%s{\"key\":\"%s\",\"eventName\":\"%s\",\"handlerType\":\"command\",\"command\":%s,\"async\":%s,\"sourcePath\":\"%s\",\"source\":\"user\",\"currentHash\":\"%s\",\"trustStatus\":\"%s\"}", \
          (i > 1 ? "," : ""), key, ev[id], cmd[id], async, file, hash, status
      }
      printf "],\"warnings\":[],\"errors\":[]}]}"
    }'
}

# Applique les `edits` de la requête dans l'ordre : `hooks.state` (`replace` vide la table d'abord) et
# `projects`, en `upsert`.
batch_write() {
  awk -F '	' -v trustf="$STATE/trust" -v projf="$STATE/projects" '
    function unq(x) { return substr(x, 2, length(x) - 2) }
    BEGIN {
      while ((getline l < trustf) > 0) { split(l, a, "\t"); if (!(a[1] in tr)) to[++tn] = a[1]; tr[a[1]] = a[2] }
      while ((getline l < projf) > 0) { split(l, a, "\t"); if (!(a[1] in pj)) po[++pn] = a[1]; pj[a[1]] = a[2] }
      close(trustf); close(projf)
      last = -1
    }
    {
      n = split($1, p, "\034")
      if (p[1] != "params" || p[2] != "edits") next
      i = p[3] + 0; if (i > last) last = i
      if (n == 4 && p[4] == "keyPath") kp[i] = unq($2)
      if (n == 4 && p[4] == "mergeStrategy") ms[i] = unq($2)
      if (n == 6 && p[4] == "value") { vn[i]++; vk[i, vn[i]] = p[5]; vf[i, vn[i]] = p[6]; vv[i, vn[i]] = unq($2) }
    }
    END {
      for (i = 0; i <= last; i++) {
        if (kp[i] == "hooks.state" && ms[i] == "replace") { split("", tr); tn = 0 }
        for (j = 1; j <= vn[i]; j++) {
          if (kp[i] == "hooks.state" && vf[i, j] == "trusted_hash") {
            if (!(vk[i, j] in tr)) to[++tn] = vk[i, j]
            tr[vk[i, j]] = vv[i, j]
          }
          if (kp[i] == "projects" && vf[i, j] == "trust_level") {
            if (!(vk[i, j] in pj)) po[++pn] = vk[i, j]
            pj[vk[i, j]] = vv[i, j]
          }
        }
      }
      printf "" > trustf
      for (i = 1; i <= tn; i++) if (to[i] in tr) printf "%s\t%s\n", to[i], tr[to[i]] > trustf
      printf "" > projf
      for (i = 1; i <= pn; i++) printf "%s\t%s\n", po[i], pj[po[i]] > projf
    }' "$STATE/req"
}

while IFS= read -r line; do
  [ -n "${FAKE_CODEX_NO_LOG-}" ] || printf '%s\n' "$line" >> "$STATE/requests"
  printf '%s\n' "$line" | flat > "$STATE/req"
  id=$(val id)
  method=$(val method)
  case "$method" in
    '"initialize"') reply '{"userAgent":"faux-codex"}' ;;
    '"initialized"') ;;
    '"config/read"') reply "$(config_read)" ;;
    '"hooks/list"')
      if [ -e "$STATE/old" ]; then missing; else reply "$(hooks_list)"; fi ;;
    '"config/batchWrite"')
      if [ -e "$STATE/old" ]; then missing; continue; fi
      if [ -e "$STATE/bump-once" ]; then
        rm -f "$STATE/bump-once"
        echo $(($(cat "$STATE/version") + 1)) > "$STATE/version"
      fi
      expected=$(val "$(printf 'params\034expectedVersion')")
      if [ -n "$expected" ] && [ "$expected" != "\"v$(cat "$STATE/version")\"" ]; then
        printf '{"id":%s,"error":{"code":-32600,"message":"Configuration was modified since last read. Fetch latest version and retry.","data":{"config_write_error_code":"configVersionConflict"}}}\n' "$id"
        continue
      fi
      batch_write
      echo $(($(cat "$STATE/version") + 1)) > "$STATE/version"
      reply "$(printf '{"status":"ok","version":"v%s","filePath":"%s/config.toml","overriddenMetadata":null}' "$(cat "$STATE/version")" "$CODEX_HOME")" ;;
    *) if [ -n "$id" ]; then missing; fi ;;
  esac
done
