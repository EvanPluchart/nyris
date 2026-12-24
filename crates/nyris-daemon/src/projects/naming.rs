//! Noms des nouveaux espaces : nettoyage, préfixe de branche, choix d'une créature.
//!
//! Valeurs et règles d'Orca (MIT, commit `aa011193`), code écrit pour Nyris : nettoyage
//! (`src/main/ipc/worktrees/paths/worktree-name-sanitization.ts`), tirage des créatures par paliers
//! (`src/shared/worktree/naming/worktree-name-suggestion.ts`), ordre du préfixe
//! (`src/main/git/repositories/git-username.ts`) et sa forme (`src/shared/git/branches/branch-prefix.ts`),
//! chemin (`src/main/ipc/worktrees/paths/worktree-logic.ts`).

use std::collections::HashSet;
use std::io::ErrorKind;
use std::path::{Component, Path, PathBuf};
use std::sync::LazyLock;

use icu_normalizer::ComposingNormalizerBorrowed;
use nyris_protocol::v1;
use regex::{Captures, Regex};

use super::creatures::CREATURES;
use super::err;
use super::git::{self, Mode};
use crate::db::CheckoutRow;
use crate::terminals::shell::settings_object;

/// Essais avant de renoncer à un nom libre.
const MAX_TRIES: u32 = 100;
/// NFC réordonne une suite de marques en temps quadratique : une suite de cette longueur devient `-`.
const MAX_MARKS: usize = 64;

/// Octets gardés d'un nom de dossier : un nom de fichier en tient 255, moins le suffixe de collision, le
/// `.lock` que git ajoute à la branche et un préfixe aplati (`evan-`). Orca n'a pas de limite ici.
// ponytail: fixe ; un préfixe aplati de plus de 45 octets ferait encore échouer git.
const MAX_NAME: usize = 200;

/// Réglages `workspaces` de `settings.json`.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct WorkspaceSettings {
    pub naming: Naming,
    pub branch_prefix: BranchPrefix,
    /// `workspaces.dir`, tel qu'écrit.
    pub dir: Option<String>,
    /// Avancer la branche locale de la base avant une création.
    pub refresh_base_on_create: bool,
}

/// Nom d'un espace sans nom saisi.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Naming {
    Creatures,
    /// `tache` : `tache-1`, `tache-2`… Déjà nettoyé, jamais vide.
    Prefix(String),
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum BranchPrefix {
    GitUsername,
    Custom(String),
    None,
}

/// Clé absente ou valeur inconnue : défaut.
pub(crate) fn workspace_settings(settings: &Path) -> WorkspaceSettings {
    let map = settings_object(settings, "workspaces").unwrap_or_default();
    let get = |key: &str| map.get(key).and_then(|v| v.as_str()).unwrap_or_default();
    let prefix = sanitize(get("naming_prefix"), cfg!(windows));
    WorkspaceSettings {
        naming: match get("naming") {
            "prefix" if !prefix.is_empty() => Naming::Prefix(cut(&prefix).to_owned()),
            _ => Naming::Creatures,
        },
        branch_prefix: match get("branch_prefix") {
            "custom" => BranchPrefix::Custom(get("branch_prefix_custom").to_owned()),
            "none" => BranchPrefix::None,
            _ => BranchPrefix::GitUsername,
        },
        dir: non_blank(get("dir")).map(str::to_owned),
        refresh_base_on_create: map
            .get("refresh_base_on_create")
            .and_then(|v| v.as_bool())
            .unwrap_or(false),
    }
}

fn non_blank(s: &str) -> Option<&str> {
    Some(s.trim()).filter(|s| !s.is_empty())
}

/// Racine des espaces : celle de l'emplacement, sinon `workspaces.dir`, sinon
/// `<home>/nyris/workspaces`. `~` développé, chemin relatif résolu depuis le dépôt. `home` vide
/// (inconnu) ou `~autre` : chemin relatif, que `plan_name` refuse.
pub(crate) fn workspaces_root(
    settings: &WorkspaceSettings,
    checkout: &CheckoutRow,
    home: &Path,
) -> PathBuf {
    let set = checkout
        .worktree_root
        .as_deref()
        .and_then(non_blank)
        .or(settings.dir.as_deref());
    let Some(dir) = set else {
        return home.join("nyris").join("workspaces");
    };
    match dir.strip_prefix('~') {
        Some("") => home.to_path_buf(),
        Some(rest) if rest.starts_with(std::path::is_separator) => {
            home.join(rest.trim_start_matches(std::path::is_separator))
        }
        Some(_) => dir.into(),
        None => Path::new(&checkout.path).join(dir),
    }
}

fn re(pattern: &str) -> Regex {
    Regex::new(pattern).expect("motif constant")
}

/// Nom de dossier ou segment de branche sûr, en NFC ; vide si rien ne reste.
pub(crate) fn sanitize(input: &str, windows: bool) -> String {
    static MARKS: LazyLock<Regex> = LazyLock::new(|| re(r"\p{M}+"));
    // Les marques invisibles (sélecteurs de variante des emoji) partent avec le reste.
    static UNSAFE: LazyLock<Regex> =
        LazyLock::new(|| re(r"[^\p{L}\p{M}\p{N}._-]+|[\p{M}&&\p{Default_Ignorable_Code_Point}]"));
    static EDGE_MARKS: LazyLock<Regex> = LazyLock::new(|| re(r"(^|[._-])\p{M}+"));
    static HYPHENS: LazyLock<Regex> = LazyLock::new(|| re(r"-{2,}"));
    static DOTS: LazyLock<Regex> = LazyLock::new(|| re(r"\.{2,}"));
    static DEVICE: LazyLock<Regex> =
        LazyLock::new(|| re(r"(?i)^(?:con|prn|aux|nul|com[1-9¹²³]|lpt[1-9¹²³]) *(?:\.|$)"));

    let s = MARKS.replace_all(input, |c: &Captures| {
        let run = &c[0];
        if run.chars().count() >= MAX_MARKS {
            "-".to_owned()
        } else {
            run.to_owned()
        }
    });
    let s = ComposingNormalizerBorrowed::new_nfc().normalize(&s);
    let s = UNSAFE.replace_all(s.trim(), "-");
    let s = EDGE_MARKS.replace_all(&s, "$1");
    let s = HYPHENS.replace_all(&s, "-");
    let s = DOTS.replace_all(&s, ".");
    let s = s.trim_matches(['.', '-']);
    if windows && DEVICE.is_match(s) {
        format!("_{s}")
    } else {
        s.to_owned()
    }
}

/// Nom nettoyé, `MAX_NAME` octets au plus.
pub(crate) fn cut(name: &str) -> &str {
    name[..name.floor_char_boundary(MAX_NAME)].trim_end_matches(['.', '-'])
}

/// `sanitize`, sans la fin `.lock` que git refuse.
pub(crate) fn branch_segment(s: &str, windows: bool) -> String {
    let s = sanitize(s, windows);
    match s.strip_suffix(".lock") {
        Some(stem) => format!("{}-lock", stem.strip_suffix('-').unwrap_or(stem)),
        None => s,
    }
}

/// Créature libre, tirée au hasard dans le premier palier qui en a une : palier 1 `nom`, palier n
/// `nom-n`. `used` : casse ignorée. `random(len)` rend un indice sous `len`.
pub(crate) fn pick_creature(
    used: &HashSet<String>,
    exhausted_tiers: u32,
    random: &mut dyn FnMut(usize) -> usize,
) -> String {
    let used: HashSet<String> = used.iter().map(|n| n.to_lowercase()).collect();
    let mut tier = u64::from(exhausted_tiers) + 1;
    loop {
        let mut free: Vec<String> = CREATURES
            .iter()
            .map(|c| match tier {
                1 => c.to_lowercase(),
                n => format!("{}-{n}", c.to_lowercase()),
            })
            .filter(|n| !used.contains(n))
            .collect();
        if !free.is_empty() {
            return free.swap_remove(random(free.len()));
        }
        tier += 1;
    }
}

/// Hasard de production pour `pick_creature` : les 32 bits bas d'un UUID v7 sont aléatoires.
pub(crate) fn random_index(len: usize) -> usize {
    uuid::Uuid::now_v7().as_u128() as u32 as usize % len
}

pub(crate) fn prefix_name(n: u32, prefix: &str) -> String {
    format!("{prefix}-{n}")
}

/// Nom d'un espace sans nom saisi, hors de `used` (casse ignorée).
pub(crate) fn generated_name(
    naming: &Naming,
    used: &HashSet<String>,
    exhausted_tiers: u32,
    random: &mut dyn FnMut(usize) -> usize,
) -> String {
    match naming {
        Naming::Creatures => pick_creature(used, exhausted_tiers, random),
        Naming::Prefix(prefix) => {
            let used: HashSet<String> = used.iter().map(|n| n.to_lowercase()).collect();
            (1..)
                .map(|n| prefix_name(n, prefix))
                .find(|n| !used.contains(&n.to_lowercase()))
                .expect("suite sans fin")
        }
    }
}

/// Préfixe des branches créées dans le dépôt `root`. `imported` : `git_username` de l'emplacement. Une
/// valeur trouvée qui ne ferait pas un segment de branche est sautée ; un préfixe `custom` est gardé
/// (la branche finale passe par `validate_branch`).
pub(crate) async fn branch_prefix(
    root: &Path,
    setting: &BranchPrefix,
    imported: Option<&str>,
) -> Option<String> {
    match setting {
        BranchPrefix::None => return None,
        BranchPrefix::Custom(custom) => {
            let parts: Vec<&str> = custom.trim().split('/').filter(|p| !p.is_empty()).collect();
            return Some(parts.join("/")).filter(|p| !p.is_empty());
        }
        BranchPrefix::GitUsername => {}
    }
    let safe = |v: &str| {
        let v = v.trim();
        (!v.is_empty() && branch_segment(v, cfg!(windows)) == v).then(|| v.to_owned())
    };
    let config = async |key: &str| {
        let out = git::git(root, &["config", "--get", key], &[], Mode::Read).await;
        safe(&out.ok()?)
    };
    for key in ["github.user", "user.username"] {
        if let Some(name) = config(key).await {
            return Some(name);
        }
    }
    match imported.and_then(safe) {
        Some(name) => Some(name),
        None => config("user.name").await,
    }
}

/// Où et comment nommer un espace.
pub(crate) struct NamePlan<'a> {
    pub naming: &'a Naming,
    /// Dossiers des espaces vivants de tous les projets : évités par un nom généré, pas par un nom saisi.
    pub used: &'a HashSet<String>,
    /// Noms retirés de l'emplacement, jamais repris.
    pub retired: &'a [String],
    pub exhausted_tiers: u32,
    pub root: &'a Path,
    /// Dossier du dépôt sous `root`.
    pub repo: &'a str,
    /// Mis tel quel devant le nom de branche : `evan/`, `evan-` ou vide.
    pub prefix: &'a str,
    pub windows: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Planned {
    /// Nom affiché : le texte saisi, sinon `dir`.
    pub display: String,
    /// Vide pour un projet dossier.
    pub dir: String,
    pub branch: String,
    pub path: PathBuf,
}

/// Nom, dossier, branche et chemin d'un nouvel espace. Chemin existant ou illisible, `taken(chemin, branche)` ou nom
/// retiré : un nom saisi prend `-2`, `-3`…, un nom généré est retiré au sort (ou compté) de nouveau.
/// `invalid_name` après 100 essais, ou si le chemin sortirait de `<root>/<repo>`.
pub(crate) fn plan_name(
    typed: &str,
    plan: &NamePlan,
    taken: &dyn Fn(&Path, &str) -> bool,
    random: &mut dyn FnMut(usize) -> usize,
) -> Result<Planned, v1::Error> {
    // `sanitize` ne laisse ni séparateur ni `..` dans le dossier : seul `repo` peut faire sortir.
    let mut parts = Path::new(plan.repo).components();
    let single = matches!(parts.next(), Some(Component::Normal(p)) if p == plan.repo);
    if !plan.root.is_absolute() || !single || parts.next().is_some() {
        return Err(err(
            "invalid_name",
            format!("invalid workspace folder {:?}", plan.root.join(plan.repo)),
        ));
    }
    let parent = plan.root.join(plan.repo);
    let retired: HashSet<String> = plan.retired.iter().map(|n| n.to_lowercase()).collect();
    let mut avoid: HashSet<String> = plan.used.union(&retired).cloned().collect();
    let base = sanitize(typed, plan.windows);
    let base = cut(&base);
    for n in 1..=MAX_TRIES {
        let dir = match (base, n) {
            ("", _) => generated_name(plan.naming, &avoid, plan.exhausted_tiers, random),
            (base, 1) => base.to_owned(),
            (base, n) => format!("{base}-{n}"),
        };
        let branch = format!("{}{}", plan.prefix, branch_segment(&dir, plan.windows));
        let path = parent.join(&dir);
        // Un lien cassé occupe aussi la place.
        if !retired.contains(&dir.to_lowercase())
            && matches!(path.symlink_metadata(), Err(e) if e.kind() == ErrorKind::NotFound)
            && !taken(&path, &branch)
        {
            return Ok(Planned {
                display: non_blank(typed).unwrap_or(&dir).to_owned(),
                dir,
                branch,
                path,
            });
        }
        avoid.insert(dir);
    }
    Err(err(
        "invalid_name",
        format!("no free workspace name after {MAX_TRIES} tries"),
    ))
}

/// Nom de branche accepté par git ; sinon `invalid_name`. `root` : le dépôt.
pub(crate) async fn validate_branch(root: &Path, b: &str) -> Result<(), v1::Error> {
    let invalid = || err("invalid_name", format!("invalid branch name {b:?}"));
    if b.is_empty() || b.starts_with('-') {
        return Err(invalid());
    }
    // Pas en opérande : `check-ref-format` prendrait `--` pour le nom.
    match git::git(root, &["check-ref-format", "--branch", b], &[], Mode::Read).await {
        // `@{-1}` est accepté mais rendu développé.
        Ok(out) if out.trim_end_matches(['\r', '\n']) == b => Ok(()),
        Ok(_) => Err(invalid()),
        Err(e) if e.code == "git_failed" => Err(invalid()),
        Err(e) => Err(e),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::projects::test_git::{isolated_env, repo, sh_git};

    fn set(names: &[&str]) -> HashSet<String> {
        names.iter().map(|n| n.to_string()).collect()
    }

    /// Entrées de `plan_name` sous `root`, dépôt `repo`, préfixe `evan`.
    fn plan<'a>(root: &'a Path, naming: &'a Naming, used: &'a HashSet<String>) -> NamePlan<'a> {
        NamePlan {
            naming,
            used,
            retired: &[],
            exhausted_tiers: 0,
            root,
            repo: "repo",
            prefix: "evan/",
            windows: false,
        }
    }

    #[test]
    fn sanitize_cases() {
        for (input, want) in [
            ("Fix login 🚀", "Fix-login"),
            ("a..b", "a.b"),
            ("a....b", "a.b"),
            ("--x--", "x"),
            (".-x-.", "x"),
            ("é", "é"),
            ("e\u{301}", "é"),
            ("🚀", ""),
            ("1\u{fe0f}\u{20e3}", "1"),
            ("❤\u{fe0f}", ""),
            ("\u{301}x-\u{301}y", "x-y"),
            ("feat/login\\x", "feat-login-x"),
            ("../..", ""),
            ("  ", ""),
            ("日本 語", "日本-語"),
            ("con", "con"),
        ] {
            assert_eq!(sanitize(input, false), want, "{input:?}");
        }
        for (input, want) in [
            ("con", "_con"),
            ("aux.txt", "_aux.txt"),
            ("Lpt9", "_Lpt9"),
            ("COM¹", "_COM¹"),
            ("com².log", "_com².log"),
            ("lpt³", "_lpt³"),
            ("com⁴", "com⁴"),
            ("com0", "com0"),
            ("console", "console"),
        ] {
            assert_eq!(sanitize(input, true), want, "{input:?}");
        }
        // 63 marques gardées, 64 : la suite entière part.
        let marks = |n| format!("x{}y", "\u{323}".repeat(n));
        assert!(sanitize(&marks(63), false).contains('\u{323}'));
        assert_eq!(sanitize(&marks(64), false), "x-y");
    }

    #[test]
    fn branch_lock_suffix() {
        assert_eq!(branch_segment("wip.lock", false), "wip-lock");
        assert_eq!(branch_segment("wip-.lock", false), "wip-lock");
        assert_eq!(branch_segment("wip.lock.x", false), "wip.lock.x");
    }

    #[test]
    fn creature_pick_skips_used_and_tiers() {
        assert_eq!(CREATURES.len(), 552);
        let mut first = |_: usize| 0;
        assert_eq!(pick_creature(&set(&[]), 0, &mut first), "nautilus");
        assert_eq!(
            pick_creature(&set(&["Nautilus", "SEAHORSE"]), 0, &mut first),
            "starfish"
        );
        let all: HashSet<String> = CREATURES.iter().map(|c| c.to_string()).collect();
        assert_eq!(pick_creature(&all, 0, &mut first), "nautilus-2");
        assert_eq!(pick_creature(&set(&[]), 2, &mut first), "nautilus-3");
        let last = pick_creature(&set(&[]), 0, &mut |len| len - 1);
        assert_eq!(last, CREATURES[551].to_lowercase());
        assert!((0..100).all(|_| random_index(3) < 3));
    }

    #[test]
    fn plan_collisions_and_retired() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("repo/nautilus")).unwrap();
        let used = set(&["libre"]);
        let retired = ["Nautilus-2".to_owned()];
        let input = NamePlan {
            retired: &retired,
            ..plan(dir.path(), &Naming::Creatures, &used)
        };
        let free = |_: &Path, _: &str| false;
        let p = plan_name("nautilus", &input, &free, &mut |_| 0).unwrap();
        assert_eq!(
            p,
            Planned {
                display: "nautilus".into(),
                dir: "nautilus-3".into(),
                branch: "evan/nautilus-3".into(),
                path: dir.path().join("repo").join("nautilus-3"),
            }
        );
        // Branche prise ; le dossier d'un autre projet ne gêne pas un nom saisi.
        let taken = |_: &Path, b: &str| b == "evan/libre";
        let p = plan_name("libre", &input, &taken, &mut |_| 0).unwrap();
        assert_eq!(p.dir, "libre-2");
        assert_eq!(
            plan_name("libre", &input, &free, &mut |_| 0).unwrap().dir,
            "libre"
        );
        // Créature dont le dossier existe : une autre, pas un suffixe.
        let p = plan_name("", &input, &free, &mut |_| 0).unwrap();
        assert_eq!(
            (p.dir.as_str(), p.display.as_str()),
            ("seahorse", "seahorse")
        );
        // Dossier et branche se nettoient chacun à leur façon ; sans préfixe, la branche est nue.
        let bare = NamePlan {
            prefix: "",
            ..input
        };
        let p = plan_name("wip.lock", &bare, &free, &mut |_| 0).unwrap();
        assert_eq!(
            (p.dir.as_str(), p.branch.as_str()),
            ("wip.lock", "wip-lock")
        );
    }

    /// Dossier et branche tiennent dans un nom de fichier, suffixe compris, que le parent existe ou non.
    #[test]
    fn long_names_are_cut() {
        let dir = tempfile::tempdir().unwrap();
        let used = set(&[]);
        let input = plan(dir.path(), &Naming::Creatures, &used);
        let long = "日".repeat(300);
        let p = plan_name(&long, &input, &|_, _| false, &mut |_| 0).unwrap();
        assert_eq!((p.display, p.dir), (long.clone(), "日".repeat(66)));
        std::fs::create_dir_all(&p.path).unwrap();
        let p = plan_name(&long, &input, &|_, _| false, &mut |_| 0).unwrap();
        assert_eq!(p.dir, format!("{}-2", "日".repeat(66)));
        // Coupé sur un tiret : il part aussi.
        let typed = format!("{}-{}", "a".repeat(199), "b".repeat(99));
        let p = plan_name(&typed, &input, &|_, _| false, &mut |_| 0).unwrap();
        assert_eq!(p.dir, "a".repeat(199));

        let file = dir.path().join("settings.json");
        let json = format!(
            r#"{{"workspaces":{{"naming":"prefix","naming_prefix":"{}"}}}}"#,
            "a".repeat(300)
        );
        std::fs::write(&file, json).unwrap();
        assert_eq!(
            workspace_settings(&file).naming,
            Naming::Prefix("a".repeat(200))
        );
    }

    /// Chemin que le système refuse de lire : pas libre pour autant. Unix seulement : Windows répond
    /// `NotFound` à un nom de 300 caractères.
    #[cfg(unix)]
    #[test]
    fn unreadable_path_is_not_free() {
        let dir = tempfile::tempdir().unwrap();
        let used = set(&[]);
        let root = dir.path().join("a".repeat(300));
        let input = plan(&root, &Naming::Creatures, &used);
        let e = plan_name("x", &input, &|_, _| false, &mut |_| 0).unwrap_err();
        assert_eq!(e.code, "invalid_name");
    }

    #[test]
    fn plan_gives_up_after_100() {
        let dir = tempfile::tempdir().unwrap();
        let used = set(&[]);
        for typed in ["x", ""] {
            let tries = std::cell::Cell::new(0);
            let taken = |_: &Path, _: &str| {
                tries.set(tries.get() + 1);
                true
            };
            let input = plan(dir.path(), &Naming::Creatures, &used);
            let e = plan_name(typed, &input, &taken, &mut |_| 0).unwrap_err();
            assert_eq!((e.code.as_str(), tries.get()), ("invalid_name", 100));
        }
    }

    #[test]
    fn plan_rejects_escape() {
        let dir = tempfile::tempdir().unwrap();
        let used = set(&[]);
        let input = |root, repo| NamePlan {
            repo,
            ..plan(root, &Naming::Creatures, &used)
        };
        let free = |_: &Path, _: &str| false;
        for repo in ["..", ".", "", "a/b", "../x", "/x"] {
            let e = plan_name("x", &input(dir.path(), repo), &free, &mut |_| 0).unwrap_err();
            assert_eq!(e.code, "invalid_name", "{repo:?}");
        }
        let relative = input(Path::new("relatif"), "repo");
        assert!(plan_name("x", &relative, &free, &mut |_| 0).is_err());
        let p = plan_name("../../x", &input(dir.path(), "repo"), &free, &mut |_| 0).unwrap();
        assert_eq!(p.path, dir.path().join("repo").join("x"));
    }

    #[test]
    fn emoji_only_name_falls_back_to_creature() {
        let dir = tempfile::tempdir().unwrap();
        let used = set(&[]);
        let input = plan(dir.path(), &Naming::Creatures, &used);
        let p = plan_name(" 🚀 ", &input, &|_, _| false, &mut |_| 0).unwrap();
        assert_eq!((p.display.as_str(), p.dir.as_str()), ("🚀", "nautilus"));
        assert_eq!(p.branch, "evan/nautilus");
    }

    #[test]
    fn prefix_naming() {
        let dir = tempfile::tempdir().unwrap();
        let naming = Naming::Prefix("tache".into());
        let pick = |used: &HashSet<String>, retired: &[String], taken: &str| {
            let input = NamePlan {
                retired,
                ..plan(dir.path(), &naming, used)
            };
            plan_name("", &input, &|_, b| b == taken, &mut |_| 0)
                .unwrap()
                .dir
        };
        assert_eq!(pick(&set(&[]), &[], ""), "tache-1");
        assert_eq!(pick(&set(&["Tache-1"]), &[], ""), "tache-2");
        assert_eq!(pick(&set(&[]), &[], "evan/tache-1"), "tache-2");
        // Les noms déjà pris ne comptent pas dans les 100 essais.
        let many: Vec<String> = (1..=150).map(|n| prefix_name(n, "tache")).collect();
        assert_eq!(pick(&set(&[]), &many, ""), "tache-151");
    }

    #[test]
    fn reads_workspace_settings() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("settings.json");
        let default = WorkspaceSettings {
            naming: Naming::Creatures,
            branch_prefix: BranchPrefix::GitUsername,
            dir: None,
            refresh_base_on_create: false,
        };
        assert_eq!(workspace_settings(&file), default);
        let read = |json: &str| {
            std::fs::write(&file, json).unwrap();
            workspace_settings(&file)
        };
        assert_eq!(
            read(r#"{"workspaces":{"naming":"prefix","naming_prefix":" ","dir":""}}"#),
            default
        );
        assert_eq!(
            read(
                r#"{"workspaces":{"naming":"prefix","naming_prefix":"ma tâche","dir":"~/x",
                    "branch_prefix":"custom","branch_prefix_custom":"equipe/evan",
                    "refresh_base_on_create":true}}"#
            ),
            WorkspaceSettings {
                naming: Naming::Prefix("ma-tâche".into()),
                branch_prefix: BranchPrefix::Custom("equipe/evan".into()),
                dir: Some("~/x".into()),
                refresh_base_on_create: true,
            }
        );
        let none = read(r#"{"workspaces":{"branch_prefix":"none"}}"#);
        assert_eq!(none.branch_prefix, BranchPrefix::None);
    }

    #[tokio::test]
    async fn branch_prefix_order() {
        let dir = tempfile::tempdir().unwrap();
        let repo = repo(dir.path());
        git::set_env(isolated_env(dir.path()));
        let user = BranchPrefix::GitUsername;
        let config = |key: &str, value: &str| sh_git(&repo, &["config", key, value]);
        config("user.name", "Evan P");
        assert_eq!(branch_prefix(&repo, &user, None).await, None);
        config("user.name", "evan");
        let got = branch_prefix(&repo, &user, None).await;
        assert_eq!(got.as_deref(), Some("evan"));
        let got = branch_prefix(&repo, &user, Some("importe")).await;
        assert_eq!(got.as_deref(), Some("importe"));
        config("user.username", "username");
        let got = branch_prefix(&repo, &user, Some("importe")).await;
        assert_eq!(got.as_deref(), Some("username"));
        config("github.user", "github");
        let got = branch_prefix(&repo, &user, Some("importe")).await;
        assert_eq!(got.as_deref(), Some("github"));
        // Valeur qui ferait une branche invalide : la suivante.
        config("github.user", "a b");
        let got = branch_prefix(&repo, &user, None).await;
        assert_eq!(got.as_deref(), Some("username"));

        assert_eq!(branch_prefix(&repo, &BranchPrefix::None, None).await, None);
        let custom = |s: &str| BranchPrefix::Custom(s.into());
        let got = branch_prefix(&repo, &custom(" /equipe//evan/ "), None).await;
        assert_eq!(got.as_deref(), Some("equipe/evan"));
        assert_eq!(branch_prefix(&repo, &custom(" / "), None).await, None);
    }

    #[tokio::test]
    async fn validate_branch_asks_git() {
        let dir = tempfile::tempdir().unwrap();
        let repo = repo(dir.path());
        git::set_env(isolated_env(dir.path()));
        // Une branche précédente existe : `@{-1}` se développerait.
        sh_git(&repo, &["checkout", "-q", "-b", "autre"]);
        for ok in ["x", "evan/nautilus", "é"] {
            validate_branch(&repo, ok).await.unwrap();
        }
        for bad in [
            "", "-x", "--", "a b", "a..b", "x.lock", "/x", "a//b", "@{-1}",
        ] {
            let e = validate_branch(&repo, bad).await.unwrap_err();
            assert_eq!(e.code, "invalid_name", "{bad:?}");
        }
        let gone = validate_branch(&dir.path().join("absent"), "x").await;
        assert_eq!(gone.unwrap_err().code, "not_found");
    }

    #[test]
    fn workspaces_root_order() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().join("home");
        let repo = dir.path().join("src").join("repo");
        let mut checkout = CheckoutRow {
            path: repo.display().to_string(),
            ..Default::default()
        };
        let mut settings = WorkspaceSettings {
            naming: Naming::Creatures,
            branch_prefix: BranchPrefix::None,
            dir: None,
            refresh_base_on_create: false,
        };
        assert_eq!(
            workspaces_root(&settings, &checkout, &home),
            home.join("nyris").join("workspaces")
        );
        settings.dir = Some("~/x".into());
        assert_eq!(workspaces_root(&settings, &checkout, &home), home.join("x"));
        settings.dir = Some("~".into());
        assert_eq!(workspaces_root(&settings, &checkout, &home), home);
        settings.dir = Some("wt".into());
        assert_eq!(
            workspaces_root(&settings, &checkout, &home),
            repo.join("wt")
        );
        checkout.worktree_root = Some(" ".into());
        assert_eq!(
            workspaces_root(&settings, &checkout, &home),
            repo.join("wt")
        );
        let own = dir.path().join("own");
        checkout.worktree_root = Some(own.display().to_string());
        assert_eq!(workspaces_root(&settings, &checkout, &home), own);
    }
}
