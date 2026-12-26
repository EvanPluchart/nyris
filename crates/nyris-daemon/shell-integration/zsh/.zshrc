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
# Première invite à `$?` = 0, quoi qu'aient laissé les fichiers lus avant (macOS : dernière ligne de
# `/etc/zshrc` sans `TERM_PROGRAM` reconnu) : sinon `exit` seul sortirait avec 1.
builtin true
