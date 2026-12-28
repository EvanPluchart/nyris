# Nyris : intégration au shell pour bash, chargée par `--rcfile`. Généré par le démon (réécrit à chaque
# démarrage) : ne pas modifier. D'après Orca (`local-pty-shell-ready-bash-rcfile.ts`,
# `shell-cwd-report.ts`, commit aa011193), Copyright (c) 2026 Lovecast Inc., MIT (voir
# `THIRD_PARTY_NOTICES.md`). Compatible bash 3.2 (macOS).
#
# Un bash de connexion ignore `--rcfile` : le démon lance `bash --rcfile <ce fichier> -i` et ce fichier
# lit d'abord ce que bash aurait lu. En connexion : `/etc/profile`, puis le premier de
# `~/.bash_profile`, `~/.bash_login`, `~/.profile` (qui charge d'ordinaire `~/.bashrc`) ; sinon
# `~/.bashrc`.

__nyris_login=${NYRIS_BASH_LOGIN-}
if [ -n "$__nyris_login" ]; then
  unset NYRIS_BASH_LOGIN
  [ -r /etc/profile ] && . /etc/profile
  if [ -r "$HOME/.bash_profile" ]; then
    . "$HOME/.bash_profile"
  elif [ -r "$HOME/.bash_login" ]; then
    . "$HOME/.bash_login"
  elif [ -r "$HOME/.profile" ]; then
    . "$HOME/.profile"
  fi
else
  unset NYRIS_BASH_LOGIN
  [ -r "$HOME/.bashrc" ] && . "$HOME/.bashrc"
fi

# OSC 7, encodé seulement quand le dossier change, renvoyé à chaque invite.
__nyris_cwd() {
  if [[ "$PWD" != "${__nyris_cwd_reported-}" ]]; then
    __nyris_cwd_reported=$PWD
    local LC_ALL=C e= c i
    for (( i = 0; i < ${#PWD}; i++ )); do
      c=${PWD:i:1}
      case $c in
        [A-Za-z0-9/._~-]) e+=$c ;;
        *) builtin printf -v c '%d' "'$c"; builtin printf -v c '%%%02X' $(( c & 255 )); e+=$c ;;
      esac
    done
    __nyris_cwd_encoded=$e
  fi
  builtin printf '\033]7;file://localhost%s\007' "${__nyris_cwd_encoded-}"
}

# Premier de `PROMPT_COMMAND` : voit le code de la commande, et le rend aux suivants.
__nyris_precmd() {
  local s=$?
  if [ -n "${__nyris_cmd-}" ]; then
    builtin printf '\033]133;D;%s\007' "$s"
    unset __nyris_cmd
  fi
  __nyris_cwd
  builtin printf '\033]133;A\007'
  __nyris_in_prompt=1
  return $s
}

# Dernier de `PROMPT_COMMAND` : B en fin d'invite, que les thèmes ont pu refaire.
__nyris_prompt_end() {
  local s=$?
  case $PS1 in
    *'\[\033]133;B\007\]'*) ;;
    *) PS1=$PS1'\[\033]133;B\007\]' ;;
  esac
  unset __nyris_in_prompt
  return $s
}

# Piège DEBUG : C avant la première commande lancée depuis l'invite. `$_` passé et rendu tel quel.
__nyris_preexec() {
  if [ -z "${__nyris_in_prompt-}${__nyris_cmd-}${COMP_LINE-}" ]; then
    case $BASH_COMMAND in
      __nyris_precmd*) ;;
      *)
        __nyris_cmd=1
        builtin printf '\033]133;C\007'
        ;;
    esac
  fi
  : "$1"
}

if [ -n "${__bp_imported-}" ]; then
  # bash-preexec (starship, atuin…) tient le piège DEBUG et `PROMPT_COMMAND` : on passe par ses
  # tableaux, qui rendent `$?` à chaque fonction.
  __nyris_bp_preexec() {
    __nyris_cmd=1
    builtin printf '\033]133;C\007'
  }
  precmd_functions=(__nyris_precmd ${precmd_functions[@]+"${precmd_functions[@]}"} __nyris_prompt_end)
  preexec_functions=(__nyris_bp_preexec ${preexec_functions[@]+"${preexec_functions[@]}"})
else
  # `${a[@]+…}` : un tableau vide sous `set -u` est une erreur avant bash 4.4.
  if [[ "$(declare -p PROMPT_COMMAND 2>/dev/null)" == "declare -a"* ]]; then
    PROMPT_COMMAND=(__nyris_precmd ${PROMPT_COMMAND[@]+"${PROMPT_COMMAND[@]}"} __nyris_prompt_end)
  else
    PROMPT_COMMAND=$'__nyris_precmd\n'"${PROMPT_COMMAND-}"$'\n__nyris_prompt_end'
  fi
  # ponytail: un piège DEBUG de l'utilisateur est gardé tel quel, sans C ni D (A, B et OSC 7 restent) ;
  # les enchaîner demanderait de rejouer son piège depuis le nôtre, comme Orca.
  if [ -z "$(trap -p DEBUG)" ]; then
    trap '__nyris_preexec "$_"' DEBUG
  fi
fi

# Un bash de connexion lit `~/.bash_logout` en sortant ; celui-ci (`-i` seulement) non : piège EXIT,
# suivi de celui que les fichiers de l'utilisateur ont pu poser.
if [ -n "$__nyris_login" ]; then
  __nyris_exit_prev=
  __nyris_exit_capture() { __nyris_exit_prev=$2; }
  __nyris_exit=$(trap -p EXIT)
  [ -z "$__nyris_exit" ] || eval "__nyris_exit_capture ${__nyris_exit#trap }"
  unset __nyris_exit
  unset -f __nyris_exit_capture
  __nyris_logout() {
    # Noms préfixés : `~/.bash_logout` et le piège de l'utilisateur voient ces locales. `set -e`
    # suspendu : `(exit …)` arrêterait sinon le shell avant son piège.
    local __nyris_s=$? __nyris_e=
    case $- in *e*) __nyris_e=1; set +e ;; esac
    [ -r "$HOME/.bash_logout" ] && . "$HOME/.bash_logout"
    # Le piège de l'utilisateur voit le vrai code de sortie.
    (exit $__nyris_s)
    eval "$__nyris_exit_prev"
    [ -z "$__nyris_e" ] || set -e
  }
  trap __nyris_logout EXIT
fi
unset __nyris_login

# Fonction `codex`, d'après Orca `codex-shell-function.ts` (MIT ; commit aa011193, Copyright (c) 2026
# Lovecast Inc., voir `THIRD_PARTY_NOTICES.md`). La TUI de Codex (0.156 et suivants) démarre sinon un
# serveur d'app partagé qui lance les hooks de tous les Codex avec l'environnement du premier terminal :
# `--no-daemon` en tête pour la TUI seule (sans sous-commande, `resume`, `fork`), jamais devant une autre
# sous-commande ni avec `--remote` ou un `--no-daemon` déjà là. Sous-commande : le premier argument (avant
# `--`) que liste la section `Commands:` de `codex --help`, lue une fois par shell (au premier appel où
# `codex` est trouvé). Définie seulement dans un terminal de Nyris (`NYRIS_HOOK`) et si l'utilisateur n'a
# pas sa propre fonction ; le mot `function` empêche un alias `codex` de réécrire l'en-tête, et l'alias
# reste le sien. `set -u` et `set -e` tenus.
if [ -n "${NYRIS_HOOK-}" ] && ! declare -F codex >/dev/null 2>&1; then
  function codex {
    local __nyris_a __nyris_l __nyris_help= __nyris_in= __nyris_sub= __nyris_skip=
    if [ -z "${__nyris_codex_nd-}" ] && command -v codex >/dev/null 2>&1; then
      __nyris_codex_nd=0
      __nyris_codex_cmds=' agents queue '
      __nyris_help=$(command codex --help 2>/dev/null </dev/null) || :
      case $__nyris_help in *--no-daemon*) __nyris_codex_nd=1 ;; esac
      while IFS= read -r __nyris_l; do
        if [ -z "$__nyris_in" ]; then
          [ "$__nyris_l" != 'Commands:' ] || __nyris_in=1
          continue
        fi
        [ -n "$__nyris_l" ] || break
        case $__nyris_l in
          '  '[!\ ]*) __nyris_a=${__nyris_l#  }; __nyris_codex_cmds+="${__nyris_a%% *} " ;;
        esac
        case $__nyris_l in
          *'[alias'*': '*']'*)
            __nyris_a=${__nyris_l#*\[alias}; __nyris_a=${__nyris_a#*: }; __nyris_a=${__nyris_a%%\]*}
            __nyris_codex_cmds+="${__nyris_a//,/ } "
            ;;
        esac
      done <<<"$__nyris_help"
    fi
    if [ "${__nyris_codex_nd-}" = 1 ]; then
      for __nyris_a in "$@"; do
        case $__nyris_a in
          --) break ;;
          --no-daemon|--remote|--remote=*) __nyris_skip=1; break ;;
          ''|-*|*[[:space:]]*) ;;
          *)
            if [ -z "$__nyris_sub" ]; then
              case $__nyris_codex_cmds in *" $__nyris_a "*) __nyris_sub=$__nyris_a ;; esac
            fi
            ;;
        esac
      done
      case $__nyris_skip/$__nyris_sub in
        /|/resume|/fork) set -- --no-daemon "$@" ;;
      esac
    fi
    command codex "$@"
  }
fi

# Première invite à `$?` = 0, quoi qu'aient laissé les fichiers lus avant (macOS : dernière ligne de
# `/etc/bashrc` sans `TERM_PROGRAM` reconnu) : sinon `exit` seul sortirait avec 1.
builtin true
