# Nyris : intégration au shell pour zsh (voir `.zshenv`). Ne pas modifier.
ZDOTDIR=${__nyris_user:-$HOME}
[[ ! -r $ZDOTDIR/.zshrc ]] || builtin source -- $ZDOTDIR/.zshrc
[[ ${ZDOTDIR-} == "${__nyris_user:-$HOME}" ]] || __nyris_user=${ZDOTDIR-}
# Ajoutés après ceux de l'utilisateur : `precmd` voit son invite finale.
builtin autoload -Uz add-zsh-hook
add-zsh-hook precmd __nyris_precmd
add-zsh-hook preexec __nyris_preexec
__nyris_restore
