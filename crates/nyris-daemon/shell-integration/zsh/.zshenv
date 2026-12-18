# Nyris : intégration au shell pour zsh, chargée par `ZDOTDIR`. Généré par le démon (réécrit à chaque
# démarrage) : ne pas modifier. D'après Orca (`zsh-startup-wrapper-builder.ts`, `shell-cwd-report.ts`,
# commit aa011193), Copyright (c) 2026 Lovecast Inc., MIT (voir `THIRD_PARTY_NOTICES.md`).
#
# Chaque fichier de ce dossier charge d'abord celui de l'utilisateur, depuis son `ZDOTDIR` (ou `$HOME`),
# puis remet le nôtre pour que zsh lise la suite ici. `.zshrc` installe les repères et rend à
# l'utilisateur son `ZDOTDIR` : `.zlogin` et les shells lancés ensuite sont les siens.

builtin typeset -g __nyris_zdotdir=$ZDOTDIR
builtin typeset -g __nyris_user=${NYRIS_USER_ZDOTDIR-}
builtin unset NYRIS_USER_ZDOTDIR
[[ $__nyris_user != "$__nyris_zdotdir" ]] || __nyris_user=

# Fonctions définies avant les fichiers de l'utilisateur : ses options ne changent pas leur lecture.
__nyris_restore() {
  if [[ -n $__nyris_user ]]; then
    builtin export ZDOTDIR=$__nyris_user
  else
    builtin unset ZDOTDIR
  fi
  builtin unset __nyris_user __nyris_zdotdir
  builtin unfunction __nyris_restore
}

__nyris_cwd() {
  builtin emulate -L zsh
  builtin setopt no_multibyte
  if [[ $PWD != ${__nyris_cwd_reported-} ]]; then
    builtin typeset -g __nyris_cwd_reported=$PWD
    local e= c i
    for (( i = 1; i <= $#PWD; i++ )); do
      c=$PWD[i]
      case $c in
        ([A-Za-z0-9/._~-]) e+=$c ;;
        (*) builtin printf -v c '%d' "'$c"; builtin printf -v c '%%%02X' $(( c & 255 )); e+=$c ;;
      esac
    done
    builtin typeset -g __nyris_cwd_encoded=$e
  fi
  builtin printf '\e]7;file://localhost%s\a' "${__nyris_cwd_encoded-}"
}

__nyris_precmd() {
  local s=$?
  builtin emulate -L zsh
  if [[ -n ${__nyris_cmd-} ]]; then
    builtin printf '\e]133;D;%s\a' $s
    builtin unset __nyris_cmd
  fi
  __nyris_cwd
  builtin printf '\e]133;A\a'
  # B en fin d'invite : les thèmes refont `PS1` à chaque invite, on le remet après eux.
  [[ $PS1 == *$'\e]133;B\a'* ]] || PS1+=$'%{\e]133;B\a%}'
}

__nyris_preexec() {
  builtin printf '\e]133;C\a'
  builtin typeset -g __nyris_cmd=1
}

ZDOTDIR=${__nyris_user:-$HOME}
[[ ! -r $ZDOTDIR/.zshenv ]] || builtin source -- "$ZDOTDIR/.zshenv"
# Le `.zshenv` de l'utilisateur peut déplacer son `ZDOTDIR` (`~/.config/zsh`).
[[ ${ZDOTDIR-} == "${__nyris_user:-$HOME}" ]] || __nyris_user=${ZDOTDIR-}
if [[ -o interactive ]]; then
  ZDOTDIR=$__nyris_zdotdir
else
  __nyris_restore
  builtin unfunction __nyris_cwd __nyris_precmd __nyris_preexec
fi
