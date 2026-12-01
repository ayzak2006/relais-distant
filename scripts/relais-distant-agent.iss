; Installateur Windows de Relais Distant Agent (Inno Setup).
; Compile : ISCC scripts\relais-distant-agent.iss (le binaire release doit déjà exister).
; Produit un .exe unique : installe l'agent, le lance, et s'enregistre dans
; « Applications » (Paramètres Windows) avec un désinstallateur complet automatique :
; arrêt de l'agent, suppression des fichiers, du raccourci de démarrage (registre) et
; de sa configuration (compte, jeton).

#define MyAppName "Relais Distant Agent"
#define MyAppVersion "0.1.0"
#define MyAppPublisher "Relais Distant"
#define MyAppExeName "relais-distant.exe"

[Setup]
AppId={{B6B6E6B8-6B7B-4B6B-9B6B-RELAISDISTANT}}
AppName={#MyAppName}
AppVersion={#MyAppVersion}
AppPublisher={#MyAppPublisher}
DefaultDirName={autopf}\{#MyAppName}
DefaultGroupName={#MyAppName}
DisableProgramGroupPage=yes
; Un seul fichier .exe en sortie, pas d'invite "extraire quelque part" : installation la plus discrète possible.
OutputDir=..\dist
OutputBaseFilename=Relais-Distant-Agent-Setup
Compression=lzma
SolidCompression=yes
ArchitecturesAllowed=x64
ArchitecturesInstallIn64BitMode=x64
PrivilegesRequired=lowest
; Aucun redémarrage, aucune fenêtre de licence : installation en quelques secondes.
WizardStyle=modern

[Languages]
Name: "french"; MessagesFile: "compiler:Languages\French.isl"

[Files]
Source: "..\dist\relais-distant.exe"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{group}\{#MyAppName}"; Filename: "{app}\{#MyAppExeName}"
Name: "{group}\Désinstaller {#MyAppName}"; Filename: "{uninstallexe}"

[Run]
; Lance l'agent juste après l'installation, sans attendre une ouverture de session.
Filename: "{app}\{#MyAppExeName}"; Description: "Lancer {#MyAppName}"; Flags: nowait postinstall skipifsilent runasoriginaluser

[UninstallRun]
; Arrête l'agent avant de supprimer ses fichiers (sinon Windows ne peut pas effacer l'exécutable en cours d'exécution).
Filename: "{cmd}"; Parameters: "/C taskkill /IM {#MyAppExeName} /F"; Flags: runhidden skipifdoesntexist; RunOnceId: "StopAgent"

[UninstallDelete]
; Lancement automatique (clé de registre) : supprimé par l'agent lui-même à l'arrêt propre, mais on
; s'assure qu'il ne reste rien si l'utilisateur désinstalle sans avoir pu lancer l'agent (ex : panne).
Type: filesandordirs; Name: "{app}"

[Code]
// Propose aussi d'effacer le compte et la configuration locale (jeton, préférences) :
// « ultra complet » signifie qu'il ne reste plus aucune trace après un Oui.
procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
var
  ConfigDir: string;
begin
  if CurUninstallStep = usPostUninstall then
  begin
    // Lancement automatique : l'agent enlève lui-même cette clé en quittant proprement ; on
    // s'assure qu'il n'en reste rien même s'il a dû être arrêté de force ci-dessus.
    RegDeleteValue(HKCU, 'Software\Microsoft\Windows\CurrentVersion\Run', 'RelaisDistantAgent');

    ConfigDir := ExpandConstant('{userappdata}\RelaisDistant');
    if DirExists(ConfigDir) then
    begin
      if SuppressibleMsgBox('Supprimer aussi la configuration locale de Relais Distant (compte connecté, préférences) ?' + #13#10 +
        'Choisis Non si tu comptes réinstaller l''agent sur ce compte Windows.', mbConfirmation, MB_YESNO, IDNO) = IDYES then
        DelTree(ConfigDir, True, True, True);
    end;
  end;
end;
