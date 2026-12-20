param(
    [string]$Project = "examples/demo_2d"
)

$cargoBin = Join-Path $env:USERPROFILE ".cargo\bin"
$env:PATH = "$cargoBin;F:\Tools\rust-dlltool;$env:PATH"

cargo run -p rusti-editor -- $Project
