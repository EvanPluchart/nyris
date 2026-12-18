# Nyris : intégration au shell pour zsh (voir `.zshenv`). Ne pas modifier.
ZDOTDIR=${__nyris_user:-$HOME}
[[ ! -r $ZDOTDIR/.zprofile ]] || builtin source -- $ZDOTDIR/.zprofile
[[ ${ZDOTDIR-} == "${__nyris_user:-$HOME}" ]] || __nyris_user=${ZDOTDIR-}
ZDOTDIR=$__nyris_zdotdir
