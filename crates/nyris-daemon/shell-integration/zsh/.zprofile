# Nyris : intégration au shell pour zsh (voir `.zshenv`). Ne pas modifier. D'après Orca (commit
# aa011193), Copyright (c) 2026 Lovecast Inc., MIT (voir `THIRD_PARTY_NOTICES.md`).
ZDOTDIR=${__nyris_user:-$HOME}
[[ ! -r $ZDOTDIR/.zprofile ]] || builtin source -- "$ZDOTDIR/.zprofile"
[[ ${ZDOTDIR-} == "${__nyris_user:-$HOME}" ]] || __nyris_user=${ZDOTDIR-}
ZDOTDIR=$__nyris_zdotdir
