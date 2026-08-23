# PowerShell script to set the application icon after building
# Usage: .\set_icon.ps1

Write-Host "Setting application icon..."

# Download rcedit if it doesn't exist
if (-not (Test-Path "rcedit.exe")) {
    Write-Host "Downloading rcedit..."
    Invoke-WebRequest -Uri "https://github.com/electron/rcedit/releases/download/v2.0.0/rcedit-x64.exe" -OutFile "rcedit.exe"
}

# Set the icon
Write-Host "Setting icon for release build..."
.\rcedit.exe target/release/ssbh_editor.exe --set-icon src/icons/SsbhEditor.ico

# Clean up
Remove-Item rcedit.exe -ErrorAction SilentlyContinue

Write-Host "Icon set successfully!" 