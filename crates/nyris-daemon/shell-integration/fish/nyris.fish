# Nyris : intégration au shell pour fish, chargée depuis `vendor_conf.d` parce que le démon a mis ce
# dossier en tête de `XDG_DATA_DIRS` pour ce lancement. Généré par le démon : ne pas modifier. D'après
# Orca (`fish-xdg-data-dirs-handoff.ts`, `fish-cwd-report.ts`, commit aa011193), Copyright (c) 2026
# Lovecast Inc., MIT (voir `THIRD_PARTY_NOTICES.md`).
#
# `vendor_conf.d` passe avant la configuration de l'utilisateur : on rend d'abord `XDG_DATA_DIRS`, et
# les repères ne partent que sur des événements, après sa configuration.
function __nyris_handoff
    set -q NYRIS_FISH_XDG_PREFIX; or return 0
    set -l prefix "$NYRIS_FISH_XDG_PREFIX"
    set -e -g NYRIS_FISH_XDG_PREFIX
    set -l dirs (string replace -- ":$prefix:" : ":$XDG_DATA_DIRS:")
    set dirs (string replace -r -a -- '^:|:$' '' "$dirs")
    if test -n "$dirs"
        set -gx XDG_DATA_DIRS "$dirs"
    else
        set -e -g XDG_DATA_DIRS
    end

    status is-interactive; or return 0

    function __nyris_prompt --on-event fish_prompt
        if not set -q __nyris_cwd_reported; or test "$PWD" != "$__nyris_cwd_reported"
            set -g __nyris_cwd_encoded (string escape --style=url -- "$PWD")
            set -g __nyris_cwd_reported "$PWD"
        end
        builtin printf '\e]7;file://localhost%s\a\e]133;A\a' "$__nyris_cwd_encoded"
    end

    function __nyris_preexec --on-event fish_preexec
        builtin printf '\e]133;C\a'
    end

    function __nyris_postexec --on-event fish_postexec
        builtin printf '\e]133;D;%s\a' $status
    end

    # Fonction `codex`, d'après Orca `codex-shell-function.ts` (MIT ; commit aa011193, Copyright (c) 2026
    # Lovecast Inc., voir `THIRD_PARTY_NOTICES.md`). La TUI de Codex (0.156 et suivants) démarre sinon un
    # serveur d'app partagé qui lance les hooks de tous les Codex avec l'environnement du premier
    # terminal : `--no-daemon` en tête pour la TUI seule (sans sous-commande, `resume`, `fork`), jamais
    # devant une autre sous-commande ni avec `--remote` ou un `--no-daemon` déjà là. Sous-commande : le
    # premier argument (avant `--`) que liste la section `Commands:` de `codex --help`, lue une fois par
    # shell (au premier appel où `codex` est trouvé). Définie seulement dans un terminal de Nyris
    # (`NYRIS_HOOK`) et si l'utilisateur n'a pas sa propre fonction : `functions -q` charge d'abord la sienne (`functions/codex.fish`), et une fonction
    # ou un alias de sa configuration, lue après ce fichier, remplace la nôtre.
    if test -n "$NYRIS_HOOK"; and not functions -q codex
        function codex
            if not set -q __nyris_codex_nd; and command -s codex >/dev/null 2>&1
                set -g __nyris_codex_nd 0
                set -g __nyris_codex_cmds agents queue
                set -l __nyris_help (command codex --help 2>/dev/null </dev/null)
                string match -q -- '*--no-daemon*' $__nyris_help; and set -g __nyris_codex_nd 1
                set -l __nyris_in 0
                for __nyris_l in $__nyris_help
                    if test $__nyris_in = 0
                        test "x$__nyris_l" = xCommands:; and set __nyris_in 1
                        continue
                    end
                    test -n "$__nyris_l"; or break
                    if string match -qr -- '^  [^ ]' $__nyris_l
                        set -ga __nyris_codex_cmds (string replace -r -- '^  (\S+).*$' '$1' $__nyris_l)
                    end
                    if string match -qr -- '\[aliases?: [^]]+\]' $__nyris_l
                        set -l __nyris_a (string replace -r -- '^.*\[aliases?: ([^]]+)\].*$' '$1' $__nyris_l)
                        set -ga __nyris_codex_cmds (string split -- ', ' $__nyris_a)
                    end
                end
            end
            if test "$__nyris_codex_nd" = 1
                set -l __nyris_sub
                set -l __nyris_skip 0
                for __nyris_a in $argv
                    test "x$__nyris_a" = x--; and break
                    if string match -qr -- '^(--no-daemon|--remote|--remote=.*)$' $__nyris_a
                        set __nyris_skip 1
                        break
                    end
                    if test -z "$__nyris_sub"; and contains -- $__nyris_a $__nyris_codex_cmds
                        set __nyris_sub $__nyris_a
                    end
                end
                if test $__nyris_skip = 0; and contains -- "$__nyris_sub" '' resume fork
                    set argv --no-daemon $argv
                end
            end
            command codex $argv
        end
    end
end
__nyris_handoff
functions -e __nyris_handoff
