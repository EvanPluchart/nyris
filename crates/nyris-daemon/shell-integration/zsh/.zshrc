# Nyris : intégration au shell pour zsh (voir `.zshenv`). Ne pas modifier. D'après Orca (commit
# aa011193), Copyright (c) 2026 Lovecast Inc., MIT (voir `THIRD_PARTY_NOTICES.md`).
#
# `/etc/zshrc` (macOS), lu juste avant, pose `HISTFILE=${ZDOTDIR:-$HOME}/.zsh_history` pendant que
# `ZDOTDIR` est le nôtre : l'historique revient à l'espace (`NYRIS_HISTFILE`), sinon à l'utilisateur.
[[ ${HISTFILE-} != "$__nyris_zdotdir/.zsh_history" ]] || HISTFILE=${NYRIS_HISTFILE:-${__nyris_user:-$HOME}/.zsh_history}
ZDOTDIR=${__nyris_user:-$HOME}
[[ ! -r $ZDOTDIR/.zshrc ]] || builtin source -- "$ZDOTDIR/.zshrc"
[[ ${ZDOTDIR-} == "${__nyris_user:-$HOME}" ]] || __nyris_user=${ZDOTDIR-}
# `precmd` après ceux de l'utilisateur : il voit son invite finale. `preexec` avant : C précède ce que
# les siens écrivent.
builtin autoload -Uz add-zsh-hook
add-zsh-hook precmd __nyris_precmd
builtin typeset -ga preexec_functions
preexec_functions=(__nyris_preexec "${preexec_functions[@]}")
__nyris_restore

# Fonction `codex`, d'après Orca `codex-shell-function.ts` (MIT ; commit aa011193, Copyright (c) 2026
# Lovecast Inc., voir `THIRD_PARTY_NOTICES.md`). La TUI de Codex (0.156 et suivants) démarre sinon un
# serveur d'app partagé qui lance les hooks de tous les Codex avec l'environnement du premier terminal :
# `--no-daemon` en tête pour la TUI seule (sans sous-commande, `resume`, `fork`), jamais devant une autre
# sous-commande ni avec `--remote` ou un `--no-daemon` déjà là. Sous-commande : le premier argument (avant
# `--`) que liste la section `Commands:` de `codex --help`, lue une fois par shell (au premier appel où
# `codex` est trouvé). Définie seulement dans un terminal de Nyris (`NYRIS_HOOK`) et si l'utilisateur n'a
# pas sa propre fonction ; le mot `function` empêche un alias `codex` de réécrire l'en-tête, et l'alias
# reste le sien. Options de l'utilisateur écartées le temps de l'appel (`emulate -L`).
if [[ -n ${NYRIS_HOOK-} ]] && ! builtin typeset -f codex >/dev/null 2>&1; then
  function codex {
    builtin emulate -L zsh
    local __nyris_a __nyris_l __nyris_help= __nyris_in= __nyris_sub= __nyris_skip=
    if [[ -z ${__nyris_codex_nd-} ]] && command -v codex >/dev/null 2>&1; then
      builtin typeset -g __nyris_codex_nd=0 __nyris_codex_cmds=' agents queue '
      __nyris_help=$(command codex --help 2>/dev/null </dev/null) || :
      [[ $__nyris_help != *--no-daemon* ]] || __nyris_codex_nd=1
      while IFS= builtin read -r __nyris_l; do
        if [[ -z $__nyris_in ]]; then
          [[ $__nyris_l != 'Commands:' ]] || __nyris_in=1
          continue
        fi
        [[ -n $__nyris_l ]] || break
        if [[ $__nyris_l == '  '[^\ ]* ]]; then
          __nyris_a=${__nyris_l#  }
          __nyris_codex_cmds+="${__nyris_a%% *} "
        fi
        if [[ $__nyris_l == *'[alias'*': '*']'* ]]; then
          __nyris_a=${__nyris_l#*\[alias}; __nyris_a=${__nyris_a#*: }; __nyris_a=${__nyris_a%%\]*}
          __nyris_codex_cmds+="${__nyris_a//,/ } "
        fi
      done <<<"$__nyris_help"
    fi
    if [[ ${__nyris_codex_nd-} == 1 ]]; then
      for __nyris_a in "$@"; do
        case $__nyris_a in
          (--) break ;;
          (--no-daemon|--remote|--remote=*) __nyris_skip=1; break ;;
          (''|-*|*[[:space:]]*) ;;
          (*)
            if [[ -z $__nyris_sub && $__nyris_codex_cmds == *" $__nyris_a "* ]]; then
              __nyris_sub=$__nyris_a
            fi
            ;;
        esac
      done
      case $__nyris_skip/$__nyris_sub in
        (/|/resume|/fork) builtin set -- --no-daemon "$@" ;;
      esac
    fi
    command codex "$@"
  }
fi

# Première invite à `$?` = 0, quoi qu'aient laissé les fichiers lus avant (macOS : dernière ligne de
# `/etc/zshrc` sans `TERM_PROGRAM` reconnu) : sinon `exit` seul sortirait avec 1.
builtin true
