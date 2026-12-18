# Nyris : intégration au shell pour PowerShell, exécutée par `-NoExit -Command` après le profil de
# l'utilisateur. Générée par le démon : ne pas modifier.
#
# Enveloppe la fonction `prompt` de l'utilisateur : D (code de la commande précédente), OSC 7, A, son
# invite, puis B. ponytail: pas de C (il faudrait un gestionnaire PSReadLine sur Entrée) ; D part donc à
# chaque invite après la première.
if ($global:__NyrisPrompt) { return }
$global:__NyrisPrompt = $function:prompt
$global:__NyrisFirst = $true
function global:prompt {
    $ok = $?
    $code = $global:LASTEXITCODE
    $e = [char]27
    $a = [char]7
    $out = ''
    if (-not $global:__NyrisFirst) {
        $status = if ($ok) { 0 } elseif ($code) { $code } else { 1 }
        $out += "$e]133;D;$status$a"
    }
    $global:__NyrisFirst = $false
    $location = $ExecutionContext.SessionState.Path.CurrentLocation
    if ($location.Provider.Name -eq 'FileSystem') {
        $out += "$e]7;" + ([System.Uri]$location.ProviderPath).AbsoluteUri + $a
    }
    $out += "$e]133;A$a" + (& $global:__NyrisPrompt) + "$e]133;B$a"
    $global:LASTEXITCODE = $code
    $out
}
