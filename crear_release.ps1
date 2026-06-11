Set-ExecutionPolicy -Scope Process -ExecutionPolicy Bypass -Force

$projectPath = "$env:USERPROFILE\OneDrive\Desktop\Radio_grabador"
$distPath    = "$projectPath\dist"
$exeSrc      = "$projectPath\target\release\radio-grabador.exe"
$exeDst      = "$distPath\RadioGrabador.exe"
$zipPath     = "$projectPath\RadioGrabador_v0.1.zip"

Set-Location $projectPath

# Agregar cargo al PATH si hace falta
if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) {
    $env:Path = $env:Path + ";" + $env:USERPROFILE + "\.cargo\bin"
}

if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) {
    Write-Host "ERROR: cargo no encontrado. Ejecuta primero instalar_y_ejecutar.ps1"
    pause
    exit 1
}

# Compilar en modo release (binario optimizado, estaticamente linkeado)
Write-Host "Compilando en release..."
cargo build --release
if ($LASTEXITCODE -ne 0) {
    Write-Host "ERROR: fallo la compilacion."
    pause
    exit 1
}
Write-Host "Compilacion OK."

# Crear carpeta dist y copiar el exe con nombre limpio
if (Test-Path $distPath) { Remove-Item $distPath -Recurse -Force }
New-Item -ItemType Directory -Path $distPath | Out-Null
Copy-Item $exeSrc $exeDst
Write-Host "Binario copiado a dist\"

# Agregar un README minimo
$readme = @"
Radio Grabador v0.1
===================
Graba audio desde cualquier dispositivo de entrada y lo guarda como MP3.

Requisitos: Windows 10 o superior (64-bit). No requiere instalacion ni
dependencias externas - solo ejecutar RadioGrabador.exe.

Las grabaciones se guardan en:
  Documentos\RadioGrabador\

"@
$readme | Set-Content "$distPath\LEEME.txt" -Encoding UTF8

# Crear el ZIP
if (Test-Path $zipPath) { Remove-Item $zipPath -Force }
Compress-Archive -Path "$distPath\*" -DestinationPath $zipPath
Write-Host "ZIP creado: RadioGrabador_v0.1.zip"

# Mostrar tamano del exe y del zip
$exeSize = [math]::Round((Get-Item $exeDst).Length / 1MB, 2)
$zipSize = [math]::Round((Get-Item $zipPath).Length / 1MB, 2)
Write-Host "  exe : $exeSize MB"
Write-Host "  zip : $zipSize MB"
Write-Host ""
Write-Host "Listo. Compartir RadioGrabador_v0.1.zip"

pause
