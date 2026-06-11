Set-ExecutionPolicy -Scope Process -ExecutionPolicy Bypass -Force

$projectPath = "$env:USERPROFILE\OneDrive\Desktop\Radio_grabador"
$logFile     = "$projectPath\build_log.txt"
$cargoExe    = "$env:USERPROFILE\.cargo\bin\cargo.exe"

function Log($msg) {
    $line = "$(Get-Date -Format 'HH:mm:ss') $msg"
    Write-Host $line
    Add-Content -Path $logFile -Value $line
}

"" | Set-Content $logFile
Log "=== Radio Grabador build log ==="

# 1. Verificar Rust
$cargoOk = (Get-Command cargo -ErrorAction SilentlyContinue) -or (Test-Path $cargoExe)

if ($cargoOk) {
    Log "OK: Rust ya instalado."
    if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) {
        $env:Path = $env:Path + ";" + $env:USERPROFILE + "\.cargo\bin"
    }
} else {
    Log "Descargando rustup-init.exe..."
    $installer = $env:TEMP + "\rustup-init.exe"
    try {
        Invoke-WebRequest -Uri "https://win.rustup.rs/x86_64" -OutFile $installer -UseBasicParsing
        Log "Descarga OK."
    } catch {
        Log "ERROR descargando rustup: $_"
        pause
        exit 1
    }

    Log "Instalando Rust (puede tardar varios minutos)..."
    $proc = Start-Process -FilePath $installer -ArgumentList "-y" -Wait -PassThru -NoNewWindow
    Log "rustup-init codigo de salida: $($proc.ExitCode)"

    $machinePath = [System.Environment]::GetEnvironmentVariable("Path", "Machine")
    $userPath    = [System.Environment]::GetEnvironmentVariable("Path", "User")
    $env:Path    = $machinePath + ";" + $userPath + ";" + $env:USERPROFILE + "\.cargo\bin"

    if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) {
        Log "ERROR: cargo no encontrado tras instalacion."
        pause
        exit 1
    }
    Log "OK: Rust instalado."
}

$cargoVer = & cargo --version 2>&1
$rustVer  = & rustc --version 2>&1
Log "cargo: $cargoVer"
Log "rustc: $rustVer"

# 2. Compilar y ejecutar
Log ""
Log "Ejecutando: cargo run"
Set-Location $projectPath

$output   = & cargo run 2>&1
$exitCode = $LASTEXITCODE

$output | ForEach-Object { Log $_ }
Log "cargo codigo de salida: $exitCode"

if ($exitCode -ne 0) {
    Log "FALLO la compilacion."
} else {
    Log "Proceso terminado OK."
}

pause
