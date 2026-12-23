# BOXBOXBOX pro iOS

Nativní aplikace pro iPhone (a iPad): **závod na jedné obrazovce** – hláška inženýra, potvrzení
směsi po zastávce, palivo, zastávka, gumy, časy, plán. Počítá server BOXBOXBOX: buď na Mac mini
(aplikace je jeho displej, `docs/API.md`), nebo **přímo v aplikaci** bez Macu
(Nastavení → Počítá → Tento iPhone). Je to stejný program v Rustu, jen vestavěný.

- `BoxCore/` – Swift balíček: data ze serveru, připojení (`/ws`), API, ukázková data ze závodu
  Spa 23. 11. 2026 a testy.
- `App/` – SwiftUI aplikace (obrazovka Závod, Nastavení, hlas a haptika).
- `project.yml` – popis projektu pro XcodeGen (z něj vznikne `Boxboxbox.xcodeproj`).

## Co je potřeba

- Mac s **Xcode** (App Store) – Mac mini M4 stačí.
- iPhone s **iOS 17** nebo novějším, kabel.
- Apple ID. Zdarma („Personal Team“) běží aplikace 7 dní, pak ji z Xcode nahraješ znovu. Placený
  Apple Developer Program to omezení nemá a umožní TestFlight.
- **XcodeGen**: `brew install xcodegen`
- **Rust** s cíli pro iOS: `rustup target add aarch64-apple-ios aarch64-apple-ios-sim`.
  Xcode si server přeloží sám (`build-core.sh`), poprvé to trvá pár minut.

## Postup (poprvé)

```
cd ~/src/boxboxbox && git pull
cd ios && xcodegen
open Boxboxbox.xcodeproj
```

1. V Xcode vlevo klikni na projekt **Boxboxbox** → target **Boxboxbox** → **Signing & Capabilities**
   → **Team**: tvoje Apple ID (Personal Team). Když Xcode hlásí obsazený Bundle Identifier, změň
   `cz.tamayo.boxboxbox.viktor` na jiný (např. `cz.tamayo.boxboxbox.viktor2`).
2. Připoj iPhone kabelem, nahoře vyber jako cíl svůj iPhone.
3. Na iPhonu zapni **Nastavení → Soukromí a zabezpečení → Režim pro vývojáře** (iPhone se restartuje).
4. V Xcode **▶ Run** (⌘R).
5. Na iPhonu poprvé: **Nastavení → Obecné → Správa VPN a zařízení** → důvěřovat svému vývojářskému
   profilu. Po spuštění aplikace povol **Místní síť**.

**PASS:** aplikace se otevře, v hlavičce je „Živě“, s běžící GT7 se hýbe rychlost a otáčky.
Bez PS5: ozubené kolo → **Ukázková data (závod Spa)** – každé 3 s další okamžik závodu (start,
box, „Nasazeno?“, cíl).
**FAIL:** „Bez serveru“ → v Nastavení zkontroluj adresu (`192.168.1.156:8099`, stejná jako
dashboard v prohlížeči) a že je povolená Místní síť (Nastavení iPhonu → BOXBOXBOX).

## Bez Macu (server v aplikaci)

- iPhone a PS5 na stejné Wi-Fi. PS5 se hledá dotazem na adresy sítě po jedné (broadcast iOS
  dovolí jen s povolením od Applu); nalezená adresa se zapamatuje.
- Aplikace musí být otevřená. 15 s po odchodu do pozadí se server zastaví a záznam uzavře, po
  návratu se spustí znovu.
- Data jsou v iPhonu zvlášť: aplikace **Soubory → V mém iPhonu → BOXBOXBOX**.
- Dashboard je jen pro tuto aplikaci (127.0.0.1:18099), z jiného zařízení se neotevře.

## Po změnách

Po `git pull` znovu `xcodegen` (jen když přibyl soubor) a ▶ Run. Testy balíčku na Macu:

```
cd ios/BoxCore && swift test
```

## Obrazovky

- **Jízda** (první stránka) – podle režimu Závod, nebo Trénink; přepínač je v hlavičce
  (Automaticky / Trénink / Závod). Na šířku velké zobrazení do držáku u volantu.
- **Dashboard** (druhá stránka) – celý web serveru: strategie, kouč, rekap, sdílení, nastavení.
- **Nastavení** – kde se počítá, adresa Macu, stav a adresa PS5, přenos dat, hlas, licence.

Stav v hlavičce: *Živě* / *Připraveno* / *Čekám na GT7* / *Hledám PS5* / *Bez serveru*.

## Přenos dat

Nastavení → Přenos dat (když počítá iPhone). Doplní se, co na druhé straně chybí: tréninky,
závody, tratě, nastavení aut, referenční kola, měření. Nic se nepřepisuje ani nemaže, soubory před
sloučením jsou v `zalohy/`. Kolo vymazané jen na jedné straně se přenosem vrátí. Záznamy jízd
(stovky MB) se nepřenášejí.

## Vývoj

- Logika bez obrazovek je v `BoxCore` a testuje se i na Linuxu: `cd ios/BoxCore && swift test`.
  Proti běžícímu serveru: `BOX_SERVER=127.0.0.1:8099 swift test` (přepíná režim – jen na zkušebních datech).
- Licence knihoven v aplikaci: `scripts/licences.py` po změně `Cargo.lock`.
- Před nahráním na TestFlight: v App Store Connect odpovědět na otázku o šifrování (aplikace jen
  dešifruje data hry algoritmem Salsa20) – prohlášení je na majiteli účtu.
