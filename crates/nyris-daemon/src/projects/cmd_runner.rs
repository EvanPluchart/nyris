//! Lanceur `.cmd` des scripts sous Windows.
//!
//! Porté d'Orca (MIT, commit `aa011193`, `src/main/workspace-hooks/setup-runner-script-text.ts`) :
//! `call` devant chaque commande (sans lui, un `npm.cmd` ne rend jamais la main au script), arrêt à la
//! première ligne en échec, comme `set -e`.

/// `if errorlevel N` veut dire « N ou plus » : un code de plantage négatif a son propre test (Orca,
/// `NONZERO_ERRORLEVEL_CHECK`).
const CHECK: &str = "if errorlevel 1 (exit /b) else if not errorlevel 0 exit /b";

/// Lanceur de `script` ; `title` déjà filtré.
pub(super) fn text(script: &str, title: &str) -> String {
    let mut out = format!(
        "@echo off\r\ntitle {title}\r\nsetlocal EnableExtensions DisableDelayedExpansion\r\n"
    );
    if script.trim_start().starts_with("#!") {
        // Refusé d'emblée : cmd n'en ferait que la moitié.
        out += "echo Nyris: this script starts with a \"#!\" interpreter line, so it needs a POSIX shell. 1>&2\r\n\
                echo Nyris: scripts run through cmd.exe on Windows, rewrite it in cmd syntax. 1>&2\r\n\
                exit /b 1\r\n";
        return out;
    }
    // Sous-programme : `exit /b` dans un bloc y perdrait son code (`cmd /c` rend celui de la dernière
    // commande).
    out += if script.is_ascii() {
        "call :nyris_script\r\nexit /b %errorlevel%\r\n:nyris_script\r\n"
    } else {
        // Le lanceur est en UTF-8, cmd le lit dans la page de codes de la console, rendue ensuite.
        // `chcp` par son chemin : seul programme externe de ces lignes, cmd le prendrait d'abord dans le
        // worktree.
        "for /f \"tokens=2 delims=:.\" %%c in ('%SystemRoot%\\System32\\chcp.com') do set /a nyris_code_page=%%c\r\n\
         if defined nyris_code_page %SystemRoot%\\System32\\chcp.com 65001 >nul\r\n\
         call :nyris_script\r\n\
         %SystemRoot%\\System32\\chcp.com %nyris_code_page% >nul & exit /b %errorlevel%\r\n\
         :nyris_script\r\n"
    };
    let mut state = State::default();
    // Début d'une commande que `^` continue à la ligne suivante.
    let mut pending = String::new();
    for raw in script.split('\n') {
        let raw = raw.strip_suffix('\r').unwrap_or(raw);
        let first = pending.is_empty();
        let segment = if first { raw.trim_start() } else { raw };
        // Le premier caractère d'une suite est échappé par le `^` ; `rem` ne se continue pas.
        let continues = if first {
            continues_on(segment, 0) && (state.in_for_set || !starts_with_rem(segment))
        } else {
            segment.is_empty() || continues_on(segment, 1)
        };
        pending += segment;
        if continues {
            continue;
        }
        let command = std::mem::take(&mut pending);
        let kept = command.trim_end();
        // `^` devant une espace finale : cmd ôte les deux.
        let kept = if kept != command && continues_on(kept, 0) {
            kept[..kept.len() - 1].trim_end()
        } else {
            kept
        };
        push_line(&mut out, kept, &mut state);
    }
    if !pending.is_empty() {
        push_line(
            &mut out,
            pending[..pending.len() - 1].trim_end(),
            &mut state,
        );
    }
    out
}

/// État de lecture de cmd entre deux lignes.
#[derive(Default)]
struct State {
    /// Blocs `( )` ouverts.
    depth: i32,
    /// Dans la liste `( )` d'un `for`.
    in_for_set: bool,
}

fn push_line(out: &mut String, command: &str, state: &mut State) {
    let mut check = false;
    if !command.is_empty() {
        let (text, skip) = call_each(command, state);
        *out += &text;
        check = !skip && !state.in_for_set;
    }
    *out += "\r\n";
    if check {
        *out += CHECK;
        *out += "\r\n";
    }
}

/// `line` avec `call` devant chaque commande, et vrai si elle ne se vérifie pas (commentaire, ou début
/// d'un bloc). `call` ne sait lancer ni `if`, ni `for`, ni `rem`, ni étiquette, ni bloc : on le met
/// devant les commandes que ces instructions lancent.
fn call_each(line: &str, state: &mut State) -> (String, bool) {
    let bytes = line.as_bytes();
    let mut text = String::new();
    let (mut copied, mut i) = (0, 0);
    let mut at_command = true;
    let (mut opens_block, mut reached, mut comment) = (false, false, false);
    while i < line.len() {
        if state.in_for_set {
            // Une liste peut tenir sur plusieurs lignes ; ses éléments sont des données.
            let end = scan(line, i, ")");
            if end == line.len() {
                break;
            }
            state.in_for_set = false;
            match for_do_end(line, end) {
                Some(end) => i = end,
                None => break,
            }
            continue;
        }
        if !at_command {
            // `)` ne finit une commande que dans un bloc.
            i = scan(line, i, if state.depth > 0 { ")&|" } else { "&|" });
            if i == line.len() {
                break;
            }
            let next = if bytes[i] == b')' {
                state.depth -= 1;
                keyword_end(line, skip_blanks(line, i + 1), "else")
            } else {
                separator_end(bytes, i)
            };
            at_command = next.is_some();
            i = next.unwrap_or(i + 1);
            continue;
        }
        if b" \t@(".contains(&bytes[i]) {
            if bytes[i] == b'(' {
                state.depth += 1;
                opens_block = true;
            }
            i += 1;
            continue;
        }
        let (word, word_end) = first_word(line, i);
        if bytes[i] == b':' || word == "rem" {
            comment = !reached;
            break;
        }
        opens_block = false;
        reached = true;
        if word == "for" {
            let start = scan(line, word_end, "(");
            if start == line.len() {
                break;
            }
            state.in_for_set = true;
            i = start + 1;
            continue;
        }
        if word == "if"
            && let Some(end) = if_condition_end(line, word_end)
        {
            i = end;
            continue;
        }
        at_command = false;
        if bytes[i] != b')' && !["call", "goto", "if"].contains(&word.as_str()) {
            text += &line[copied..i];
            text += "call ";
            copied = i;
        }
    }
    (text + &line[copied..], comment || opens_block)
}

/// Premier mot d'une commande, en minuscules, et sa fin ; un `^` de continuation peut le précéder.
fn first_word(line: &str, i: usize) -> (String, usize) {
    let start = i + usize::from(line.as_bytes().get(i) == Some(&b'^'));
    let end = scan(line, start, " \t&|<>()\"^:/");
    (line[start..end].to_ascii_lowercase(), end)
}

/// Fin d'un `&`, `&&` ou `||` qui commence une commande ; `None` : tube, ou redirection `>&`.
fn separator_end(line: &[u8], i: usize) -> Option<usize> {
    let doubled = line.get(i + 1) == Some(&line[i]);
    if line[i] == b'|' {
        return doubled.then_some(i + 2);
    }
    if i > 0 && b"<>".contains(&line[i - 1]) {
        return None;
    }
    Some(i + 1 + usize::from(doubled))
}

fn starts_with_rem(line: &str) -> bool {
    let start = line.len() - line.trim_start_matches([' ', '\t', '@', '(']).len();
    start < line.len() && first_word(line, start).0 == "rem"
}

/// Fin de la condition d'un `if` ; `None` si elle est incomplète.
fn if_condition_end(line: &str, from: usize) -> Option<usize> {
    const ARGUMENTS: &str = " \t,;=";
    let (mut word, mut end) = token(line, from, ARGUMENTS);
    if word == "/i" {
        (word, end) = token(line, end, ARGUMENTS);
    }
    if word == "not" {
        (word, end) = token(line, end, ARGUMENTS);
    }
    if word.is_empty() {
        return None;
    }
    if !["exist", "defined", "errorlevel", "cmdextversion"].contains(&word.as_str()) {
        // Opérande gauche lu ; `==` peut porter le droit.
        let (operator, after) = token(line, end, " \t,;");
        if operator.len() > 2 && operator.starts_with("==") {
            return Some(after);
        }
        if !["==", "equ", "neq", "lss", "leq", "gtr", "geq"].contains(&operator.as_str()) {
            return None;
        }
        end = after;
    }
    let (right, end) = token(line, end, ARGUMENTS);
    (!right.is_empty()).then_some(end)
}

/// Fin du `do` qui suit la `)` d'une liste de `for`.
fn for_do_end(line: &str, set_end: usize) -> Option<usize> {
    let end = keyword_end(line, skip_blanks(line, set_end + 1), "do")?;
    matches!(line.as_bytes().get(end), Some(b' ' | b'\t')).then_some(end)
}

/// Mot suivant, en minuscules, et sa fin.
fn token(line: &str, from: usize, separators: &str) -> (String, usize) {
    let bytes = line.as_bytes();
    let mut start = from;
    while start < bytes.len() && separators.as_bytes().contains(&bytes[start]) {
        start += 1;
    }
    let end = scan(line, start, &format!("{separators}&|<>()"));
    (line[start..end].to_ascii_lowercase(), end)
}

/// `line` finit par un `^` ni cité ni échappé : cmd la joint à la suivante.
fn continues_on(line: &str, from: usize) -> bool {
    line.ends_with('^') && walk(line, from, "") > line.len()
}

/// Premier des caractères `stops` (ASCII) hors guillemets et échappements `^`, sinon la fin.
fn scan(line: &str, from: usize, stops: &str) -> usize {
    walk(line, from, stops).min(line.len())
}

/// Un `^` en dernier caractère mène un cran après la fin.
fn walk(line: &str, from: usize, stops: &str) -> usize {
    let bytes = line.as_bytes();
    let mut i = from;
    while i < bytes.len() && !stops.as_bytes().contains(&bytes[i]) {
        i = match bytes[i] {
            b'"' => match line[i + 1..].find('"') {
                Some(n) => i + n + 2,
                None => bytes.len(),
            },
            b'^' => i + 1 + line[i + 1..].chars().next().map_or(1, char::len_utf8),
            _ => i + 1,
        };
    }
    i
}

fn skip_blanks(line: &str, from: usize) -> usize {
    line.len() - line[from..].trim_start_matches([' ', '\t']).len()
}

fn keyword_end(line: &str, from: usize, keyword: &str) -> Option<usize> {
    let end = from + keyword.len();
    let found = line.get(from..end)?.eq_ignore_ascii_case(keyword);
    let bounded = matches!(line.as_bytes().get(end), None | Some(b' ' | b'\t' | b'('));
    (found && bounded).then_some(end)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Lignes du script dans le lanceur, `CHECK` abrégé en `✓`.
    fn body(script: &str) -> Vec<String> {
        let text = text(script, "Setup");
        let (_, body) = text.split_once("\r\n:nyris_script\r\n").expect(&text);
        let body = body.strip_suffix("\r\n").unwrap();
        body.split("\r\n")
            .map(|l| if l == CHECK { "✓" } else { l }.to_owned())
            .collect()
    }

    /// Cas des tests d'Orca (`setup-runner-script-text.test.ts`).
    #[test]
    fn calls_each_command_and_stops_at_the_first_failure() {
        for (script, want) in [
            (
                "echo one\necho two",
                &["call echo one", "✓", "call echo two", "✓"][..],
            ),
            (
                "for %%f in (a b) do npm run %%f",
                &["for %%f in (a b) do call npm run %%f", "✓"],
            ),
            (
                ":: a\nrem b\nREM ( c\nx",
                &[":: a", "rem b", "REM ( c", "call x", "✓"],
            ),
            ("goto s\n:s\nx", &["goto s", "✓", ":s", "call x", "✓"]),
            (
                "if not exist node_modules (\n  npm install\n) else (\n  npm ci\n)",
                &[
                    "if not exist node_modules (",
                    "call npm install",
                    "✓",
                    ") else (",
                    "call npm ci",
                    "✓",
                    ")",
                    "✓",
                ],
            ),
            (
                "pnpm i && pnpm build || exit /b 3",
                &["call pnpm i && call pnpm build || call exit /b 3", "✓"],
            ),
            (
                "echo \"a & b\" 2>&1 | more",
                &["call echo \"a & b\" 2>&1 | more", "✓"],
            ),
            ("npm run ^\r\n  build", &["call npm run ^  build", "✓"]),
            (
                "if \"%A%\"==\"1\" npm i",
                &["if \"%A%\"==\"1\" call npm i", "✓"],
            ),
            ("a\n\nb", &["call a", "✓", "", "call b", "✓"]),
        ] {
            assert_eq!(body(script), want, "{script}");
        }
    }

    #[test]
    fn shebang_refused_and_utf8_read() {
        let refused = text("#!/bin/bash\nrm x", "Setup");
        assert!(refused.ends_with("exit /b 1\r\n"), "{refused}");
        assert!(!refused.contains("rm x"));
        let accents = text("echo é", "Setup");
        // `chcp` est un programme, que cmd cherche d'abord dans le dossier courant : le worktree.
        let full = r"%SystemRoot%\System32\chcp.com";
        assert!(accents.contains(&format!("{full} 65001 >nul")), "{accents}");
        assert_eq!(accents.matches(full).count(), 3, "{accents}");
        assert!(!accents.replace(full, "").contains("chcp"), "{accents}");
        assert!(accents.ends_with(&format!("call echo é\r\n{CHECK}\r\n")));
    }
}
