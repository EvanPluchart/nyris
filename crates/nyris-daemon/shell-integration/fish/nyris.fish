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
end
__nyris_handoff
functions -e __nyris_handoff
