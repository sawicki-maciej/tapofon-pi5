# Tapofon · Raspberry Pi 5

[English](README.md) · [Panel](https://github.com/sawicki-maciej/tapofon-panel/blob/main/README.pl.md) · [Obudowa i stojaki](https://github.com/sawicki-maciej/tapofon-case/blob/main/README.pl.md) · [Serwis i testy](docs/maintenance.md)

Połóż kartę NFC, żeby włączyć album albo utwór. PN532 odczytuje UID przez SPI.
Program w Ruście wybiera pliki na udziale SMB z TrueNAS. MPD wysyła dźwięk
przez BlueALSA i Bluetooth A2DP do Edifiera D12. Opcjonalny CrowPanel służy
do zmiany głośności, pauzy i zmiany utworów.

[Przygotuj bibliotekę na TrueNAS](docs/library.pl.md). Znajdziesz tam
przykłady folderów, playlist M3U/M3U8, okładek i wznawiania audiobooków.
Panel v2 pokazuje okładkę, tytuł, wykonawcę, album, czas, pozycję w kolejce
i pierścień postępu. Starszy panel zachowuje podstawowe funkcje. Pełny
widok wymaga v2 na obu urządzeniach.

**Na razie sprawdzone na jednym Pi 5.** Wyniki i to, co zostało do sprawdzenia, są
w [zapisie prób](docs/bench.md). Zacznij na stole, z
Wi-Fi lub Ethernetem, jednym małym albumem na NAS i nisko ustawioną głośnością D12.
Odłóż montaż obudowy i podłączenie panelu do chwili, gdy karta uruchomi muzykę.
Przygotuj Pi 5 z chłodzeniem i zasilaczem, microSD (w projekcie 64 GB), PN532
z SPI 3,3 V, karty ISO 14443A, osobno zasilany D12 i zaufaną sieć domową.

## 1. Pobierz obraz

Na komputerze otwórz [Actions → Tapofon SD](https://github.com/sawicki-maciej/tapofon-pi5/actions/workflows/image.yml).
Zaloguj się do GitHuba, wybierz najnowszy udany przebieg na `main` i sprawdź nazwę
urządzenia w nazwie artefaktu. Obrazy `e9c3835` i starsze nie potrafią obudzić czytnika
po włączeniu zasilania. Plik obrazu wewnątrz ZIP ma identyczną nazwę
dla wszystkich profili. Pobierz artefakt
`tapofon-rpi5-<urządzenie>-<commit>`. Po 14 dniach artefakt wygasa. Mając uprawnienia
do zapisu, możesz wybrać **Run workflow**. Opcjonalnie podaj neutralną nazwę
hosta i próg `card_removal_ms`. Domyślne wartości to `tapofon` i 1500 ms.
Parametry i logi są publiczne. Nie podawaj tam
danych sieci, haseł ani kluczy.

Rozpakuj ZIP. W katalogu z plikiem .zst sprawdź sumę, kompresję i rozpakuj obraz.
Na macOS zainstaluj wcześniej zstd przez `brew install zstd`. Na Linuksie
możesz użyć `sha256sum -c`. Po każdym błędzie przerwij.

```sh
shasum -a 256 -c tapofon-rpi5.img.zst.sha256
zstd -t tapofon-rpi5.img.zst
zstd -d tapofon-rpi5.img.zst
```

Do budowania lokalnie przygotuj Linux ARM64, Nix 2.26 lub nowszy, Bash,
GNU coreutils, zstd i kilkadziesiąt GB miejsca. Na Apple Silicon użyj maszyny
wirtualnej z Linuksem ARM64. Linux x86 wymaga buildera ARM albo emulatora.
Polecenie `bash scripts/build-image` zapisze domyślny obraz w `dist/`.
Własną nazwę możesz podać od razu przez `bash scripts/build-image player-2`.

Dla kilku egzemplarzy skopiuj [devices.json](examples/devices.json) poza
repozytorium i wybierz dla każdego neutralną nazwę. Będzie też nazwą hosta.
Plik trafi do magazynu Nix, więc wpisuj tylko publiczne ustawienia. Uruchom
budowanie dla każdego egzemplarza osobno.

```sh
bash scripts/build-image player-1 examples/devices.json
bash scripts/build-image player-2 examples/devices.json
```

Przykłady tworzą oddzielne obrazy w `dist/player-1/` i `dist/player-2/`.
Podstaw ścieżkę do własnego pliku. Drugi profil ma próg `cardRemovalMs`
wynoszący 2500 ms zamiast domyślnych 1500 ms. SSH, sieć, głośnik i mapę kart
skonfiguruj osobno na każdym urządzeniu. [Aktualizacje i serwis](docs/maintenance.md).

## 2. Skonfiguruj SSH, Wi-Fi i Tailscale

W Raspberry Pi Imager wybierz własny obraz `tapofon-rpi5.img`. Sprawdź
właściwą kartę. **Zapis usuwa jej poprzednią zawartość.** Pomiń personalizację
Raspberry Pi OS, poczekaj na weryfikację, wysuń kartę i włóż ją ponownie.

Na komputerze użyj Pythona 3.9+ i OpenSSH. Kreator działa lokalnie na świeżo
zapisanej partycji FAT. Przykład dotyczy macOS. Na Linuksie zamień
`/Volumes/FIRMWARE` na punkt montowania karty, często
`/run/media/$USER/FIRMWARE`. Wybierz jeden klucz publiczny, do którego masz
klucz prywatny. Klucz prywatny zostaje na komputerze.

```sh
ssh-keygen -lf ~/.ssh/id_ed25519.pub
python3 -I /Volumes/FIRMWARE/prepare.py ~/.ssh/id_ed25519.pub --wifi --tailscale
```

Porównaj odcisk klucza. Podaj dwuliterowy kod kraju użytkowania, nazwę sieci
i hasło WPA2 Personal. W [konsoli Tailscale](https://login.tailscale.com/admin/settings/keys)
utwórz **jednorazowy Auth key** z krótkim terminem ważności. Wyłącz Reusable
i Ephemeral. Wklej go wyłącznie w ukrytym polu kreatora. Jeśli sieć wymaga
zatwierdzania urządzeń, wybierz Pre-approved, o ile zasady sieci na to
pozwalają, albo zatwierdź Pi po rejestracji.

- Pomiń `--wifi` dla Ethernetu z DHCP. Pomiń `--tailscale`, aby pozostawić Tailscale wyłączony.
- Do automatyzacji zastąp `--tailscale` przez
  `--tailscale-file /prywatny/katalog/urzadzenie.authkey`. Każdy Pi wymaga osobnego klucza.
- **FAT nie ma szyfrowania.** Pilnuj karty. Aby uniknąć zapisu haseł i tokenu
  na FAT, podaj tylko plik publiczny, podłącz Ethernet i dokończ przez SSH.
- Bezpiecznie odmontuj kartę, umieść ją w wyłączonym Pi i podłącz czytnik.

Domyślnie dostęp SSH ma wyłącznie root z wybranym kluczem. Aby zezwolić na
logowanie tożsamością z tailnetu na adresie Tailscale, przeczytaj
[instrukcję Tailscale SSH](docs/access.pl.md#opcjonalne-tailscale-ssh).
Po rejestracji użyj przez LAN `tapofon-setup tailscale-ssh on`, `off` lub
`status`. W kreatorze służy do tego `--tailscale-ssh`. Obraz nie zawiera klucza
administratora. Przy pierwszym starcie bez prawidłowego klucza SSH pozostaje
wyłączone. [Instrukcja połączeń i odzyskiwania dostępu](docs/access.pl.md)
obejmuje też ręczne przygotowanie, weryfikację hosta i późniejszą zmianę Wi-Fi.

## 3. Podłącz PN532 i sprawdź karty

Przewody i przełączniki zmieniaj przy **odłączonym zasilaniu**. Sprawdź napięcie
oraz tabelę SPI na swoim module. Dla układu zgodnego z [Elechouse V3](https://www.elechouse.com/elechouse/images/product/PN532_module_V3/PN532_%20Manual_V3.pdf)
ustawienie SPI to 1 OFF i 2 ON. Linie GPIO Pi pracują przy 3,3 V.
IRQ i RST pozostają wolne.

| PN532 | Fizyczny pin Pi | Sygnał |
| --- | ---: | --- |
| VCC | 1 | 3,3 V |
| GND | 6 | Masa |
| MOSI | 19 | GPIO10 |
| MISO | 21 | GPIO9 |
| SCK | 23 | GPIO11 |
| SS / SSEL | **29** | **GPIO5** |

W pierwszym egzemplarzu zasilanie i masa idą z pinów 17 (3,3 V) i 25 (masa) zamiast 1 i 6.
Sygnały są te same, a wszystkie przewody są w rzędzie pinów nieparzystych. W tym rzędzie
nie ma 5 V, więc wtyczka przesunięta o kilka pinów nie poda 5 V na moduł ani na GPIO.
Za przewodem SS zostaje pięć wolnych pinów (31–39). Jeśli przełączniki trybu są zaklejone
folią, zdejmij ją, zanim je ustawisz. Po włączeniu zasilania musi świecić dioda PWR modułu.
Jeśli nie świeci, odłącz zasilanie i policz piny jeszcze raz.

Nakładka `spi0-1cs` przenosi CS0 na GPIO5. Pozostaw fizyczny pin 24 wolny.
Sterownik pracuje w trybie 0 przy 500 kHz i programowo odwraca kolejność bitów.

Włącz Pi i odczekaj kilka minut. Z komputera połącz się poleceniem poniżej.
Jeśli zmieniłeś nazwę, podstaw swoją. Gdy mDNS nie działa, odszukaj adres
w dzierżawach DHCP na routerze.

```sh
ssh -o IdentitiesOnly=yes -i ~/.ssh/id_ed25519 root@tapofon.local
```

Dalsze polecenia wykonuj **na Pi jako root**. Sprawdź `nmcli device status`
i ewentualnie `tailscale status`. Do późniejszego dołączenia do Tailscale
służy `tapofon-setup tailscale`.

```sh
systemctl stop tapofon
ls -l /dev/spidev0.0
tapofon scan
```

Szukaj komunikatu `PN532 firmware`. Zostaw czytnik pusty do pojawienia się
`Ready for a card`. Najpierw połóż kartę z okładką na dwie minuty bez ruchu.
Powtórz próbę przez ściankę obudowy. Na każde położenie powinien pojawić się
jeden UID. `Read gap` podaje liczbę pustych odczytów i czas do odzyskania
odczytu. Jeśli przy nieruchomej karcie pojawi się `Ready for a card`, sprawdź
ułożenie i odległość od anteny. W razie potrzeby zwiększ `cardRemovalMs`
w profilu i powtórz próbę przed odtwarzaniem.

Zdejmij kartę i poczekaj na `Ready for a card`, zanim ponownie ją położysz.
Zapisz UID prywatnie i powtórz skan dziesięciu kart
w odwrotnej kolejności. Sprawdź stabilność i unikalność przed wydrukiem
okładek. Program tylko czyta karty. Identyczne UID wybiorą tę samą muzykę.
Zakończ przez Ctrl+C.

## 4. Sparuj D12

Włącz tryb parowania Bluetooth na D12. Odłącz telefon, który może przejmować
połączenie. Sprawdź `systemctl is-active bluetooth bluealsa`. Uruchom
`bluetoothctl` i w jego konsoli wpisz kolejno poniższe polecenia.

```text
power on
agent on
default-agent
scan on
```

Poczekaj na D12. Zastąp przykładowy adres we wszystkich poleceniach adresem
własnego głośnika. Pomiń `pair`, jeśli jest już sparowany.

```text
scan off
pair 00:00:5E:00:53:01
trust 00:00:5E:00:53:01
connect 00:00:5E:00:53:01
info 00:00:5E:00:53:01
quit
```

Wynik `bluealsa-cli list-pcms` powinien zawierać ścieżkę kończącą się
na `/dev_00_00_5E_00_53_01/a2dpsrc/sink` z cyframi Twojego adresu.
Przed przejściem dalej sprawdź obecność tej ścieżki PCM.

## 5. Odtwórz pierwszy plik

Na TrueNAS przygotuj niewielki udział SMB 3.1.1 z osobnym kontem mającym
wyłącznie prawa przechodzenia przez katalogi i odczytu. Nazwa udziału bez
spacji, podkatalogi mogą mieć spacje i polskie litery. Numeruj pliki od 01,
02 itd., ponieważ odtwarzacz sortuje według ścieżek.

```sh
tapofon-setup
tapofon-check
```

Podaj MAC sparowanego D12, udział w formacie `//nas.example/Music`, użytkownika
i hasło. Poświadczenia pozostają na Pi. Sprawdź wpis `cifs` dla
`/srv/tapofon/nas` oraz widoczne pliki. Usługi kart i panelu mogą być
jeszcze nieaktywne. **Aktualizuj indeks tylko przy dostępnym i zamontowanym NAS.**

```sh
mpc update --wait nas
mpc listall nas | head -20
mpc volume 25
tapofon play 'nas/Album/01.flac'
mpc status
```

Użyj ścieżki z listy. Sprawdź, czy **słyszysz muzykę na D12**. Wypróbuj
`mpc pause`, `mpc play`, `mpc stop` i `tapofon play 'nas/Album'`.

## 6. Przypisz karty i dodaj ekran

Zamiast sztucznych UID wpisz odczytane identyfikatory i rzeczywiste ścieżki.

```sh
tapofon bind 00112233 'nas/Album'
tapofon bind 11223344 'nas/Other/01.flac'
systemctl start tapofon
systemctl status tapofon
```

Przy ustawieniach domyślnych zostaw czytnik pusty przez około dwie sekundy
przed pierwszym lub ponownym przyłożeniem. Krótkie przerwy odczytu są ignorowane.
Po zabraniu muzyka gra dalej. Inna karta od razu zmienia wybór, także obok karty,
która dalej leży na czytniku. Ta sama karta uruchomi się ponownie dopiero wtedy,
gdy czytnik nie widział jej przez około dwie sekundy, nawet jeśli w międzyczasie
grała inna. Ponowne położenie tej samej po potwierdzonym zdjęciu zaczyna
muzykę od początku. Audiobook wznawia się, gdy cała kolejka pochodzi
z `Audiobooki/` lub `Audiobooks/` na udziale. Nieznana karta zachowuje kolejkę.
Po zmianie przypisania wystarczy nowe przyłożenie. Po każdym `scan` ponownie
uruchom usługę. Automatyczny start wymaga pliku przypisań.

Teraz wykonaj [kopię i instalację CrowPanelu](https://github.com/sawicki-maciej/tapofon-panel/blob/main/README.pl.md).
Użyj `tapofon-setup panel` ze stabilną ścieżką USB. Osobna usługa
`tapofon-paneld` steruje MPD. Obrót o jeden skok zmienia głośność MPD o 2 punkty,
najwyżej do 80%. Panel pokazuje ten zakres jako 0–100%.
Klik pauzuje lub wznawia. Przy zatrzymanej kolejce klik nie włącza muzyki.
Przesunięcie palcem przez środek ekranu w lewo włącza następny utwór, w prawo poprzedni.
Limit pokrętła nie ogranicza fizycznego regulatora D12 ani bezpośrednich klientów MPD.

## 7. Sprawdź przed montażem

- Zostaw kartę na czytniku na czas utworu. Obserwuj w `mpc status`, czy
  utwór nie startuje ponownie, zwłaszcza w zamkniętej obudowie.
- Zrestartuj Pi z kartą na czytniku. Powinno być cicho do zdjęcia i ponownego
  przyłożenia. Sprawdź zatrzymanie po ostatnim utworze.
- Wyłącz D12 na pół minuty i włącz ponownie. Poczekaj na powrót PCM.
  Próby połączenia odbywają się mniej więcej co 15 sekund. Przyłóż kartę ponownie.
- Odtwórz cały album w docelowym miejscu. Zatrzymanie na początku utworu
  wskazuje na wolne połączenie z udziałem. Sprawdź `journalctl -b -u tapofon-connect`.
- Odłącz NAS i sprawdź powrót połączenia. Ponów wybór. Podczas muzyki odłącz
  i podłącz panel. Sprawdź też działanie po dwóch godzinach ciszy i następnego dnia.
- Powtórz odczyty przez wydruk i sprawdź temperaturę w zamkniętym korpusie.
  Przed odłączeniem prądu użyj `systemctl poweroff`.

Przy problemach zacznij od `tapofon-check` oraz `journalctl -b -u tapofon -u mpd`.
Przed publikacją usuń prywatne identyfikatory z logów.
[Diagnostyka, kopie i aktualizacje](docs/maintenance.md) · [Licencja MIT](LICENSE)
