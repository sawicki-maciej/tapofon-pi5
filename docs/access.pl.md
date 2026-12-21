# Połączenie z Pi i pierwszy start

[English](access.md) · [Obraz i podłączenie](../README.pl.md) · [Serwis](maintenance.md)

## Wybierz sposób konfiguracji

Publiczny obraz nie zawiera klucza administratora, hasła, ustawień Twojej sieci
ani tożsamości Tailscale. Po zapisaniu obrazu wyjmij kartę, włóż ją ponownie
i odszukaj partycję FIRMWARE. Na komputerze uruchom jedno z poleceń z tabeli.
[Kreator](../tools/prepare.py) korzysta lokalnie z Pythona 3.9+ i OpenSSH.
Uruchamiaj go wyłącznie ze świeżo zapisanej, zaufanej karty.

```sh
card=/Volumes/FIRMWARE
pub="$HOME/.ssh/id_ed25519.pub"
ssh-keygen -lf "$pub"
```

Na Linuksie podstaw rzeczywisty punkt montowania karty. Ustal go przez
`lsblk -o NAME,LABEL,MOUNTPOINTS`. Przykładowa ścieżka to
`/run/media/$USER/FIRMWARE`.

| Pierwszy start | Polecenie na komputerze |
| --- | --- |
| Tylko Ethernet | `python3 -I "$card/prepare.py" "$pub"` |
| Wi-Fi bez kabla | `python3 -I "$card/prepare.py" "$pub" --wifi` |
| Wi-Fi i automatyczna rejestracja | `python3 -I "$card/prepare.py" "$pub" --wifi --tailscale` |
| Ethernet i rejestracja bez pytań | `python3 -I "$card/prepare.py" "$pub" --tailscale-file "$HOME/.secrets/device.authkey"` |

Wybierz własny plik .pub. Porównaj odcisk SHA-256 z wynikiem kreatora.
Jeśli potrzebujesz osobnego klucza, użyj `ssh-keygen -t ed25519 -f ~/.ssh/tapofon`
z wolną nazwą pliku i hasłem. Do kreatora przekaż plik .pub. W poleceniu
`ssh -i` użyj pasującego klucza prywatnego, który zostaje na komputerze.
Pi nie pobiera kluczy z GitHuba. Nie ma hasła domyślnego ani logowania
awaryjnego. Zadbaj o bezpieczną kopię klucza.

Kreator nie nadpisuje przygotowanej karty. Po przerwaniu pracy sprawdź pliki
z tabeli poniżej. Przed ponowną próbą usuń tylko niekompletne pliki konfiguracji
oraz ewentualne pozostałości `.setup-*`. Bezpiecznie odmontuj kartę.
**Karta nie ma szyfrowania.** Osoba z dostępem do niej może czytać i zmieniać
dane. Po udanym imporcie Pi usuwa pliki z FAT, co nie gwarantuje wymazania
danych. Nie wysyłaj kluczy, danych sieci ani spersonalizowanego obrazu do Git,
Nix ani GitHub Actions.

## Co odczytuje Pi

Przy konfiguracji ręcznej zapisz potrzebne pliki w głównym katalogu FIRMWARE
jako zwykły tekst, bez dodatkowego rozszerzenia. Usługa importu działa przed
NetworkManagerem, OpenSSH i tailscaled. Przy restarcie sprawdza nowe pliki.

| Plik | Format i działanie |
| --- | --- |
| `tapofon.pub` | Wymagany za pierwszym razem. Jeden zwykły klucz publiczny OpenSSH, najlepiej Ed25519. Opcje, certyfikaty, klucze prywatne i kolejne wiersze są odrzucane. Do `/root/.ssh/authorized_keys` (0600) trafia tylko typ i treść klucza. Istniejący niepusty plik pozostaje bez zmian. |
| `tapofon.country` | Dwie wielkie litery kodu kraju użytkowania. Pi zapisuje kod i przy starcie ustawia go przez `iw reg set` przed połączeniem z siecią. |
| `tapofon.nmconnection` | Opcjonalny [profil NetworkManagera](../examples/tapofon.nmconnection.example). Wpisz nazwę i hasło WPA2 Personal na karcie. Kreator obsługuje spacje i znaki specjalne. NetworkManager sprawdza format przed zapisem w `/etc/NetworkManager/system-connections/` (0600). |
| `tapofon.authkey` | Opcjonalny klucz Tailscale typu Auth key w jednym wierszu. Plik źródłowy przechowuj poza repozytorium z uprawnieniami 0600. Kreator pozostawia go na komputerze. |
| `tapofon-ssh.authkey` | Opcjonalny wariant z włączonym Tailscale SSH. Użyj dokładnie jednego z dwóch plików .authkey. |

Jeśli na nowej karcie zabraknie poprawnego klucza administratora, SSH pozostanie
wyłączone, a pozostałe pliki zostaną na FAT. Popraw plik publiczny przed
ponownym startem. Podmiana klucza na FAT nie zmieni wcześniej zapisanego
klucza. Przed aktualizacją starego systemu sprawdź zawartość authorized_keys.
Zachowaj działającą sesję do czasu sprawdzenia nowej. Po utracie jedynego
klucza skorzystaj z zaufanej kopii lub przygotuj drugą kartę z nowym kluczem.

## Sprawdź pierwsze połączenie

Użyj zaufanej sieci domowej. Jeśli masz niezależnie zweryfikowany odcisk
klucza serwera, porównaj go z tym w SSH. Nowa instalacja tworzy nowy klucz
serwera. W razie niespodziewanej zmiany przerwij próbę i wyjaśnij przyczynę.
Gdy mDNS nie działa, użyj adresu z dzierżaw DHCP routera.

```sh
ssh -o IdentitiesOnly=yes -i ~/.ssh/id_ed25519 root@tapofon.local
```

Na Pi sprawdź `systemctl status tapofon-seed sshd`, `nmcli device status`
i `iw reg get`. Porównaj wynik `ssh-keygen -lf /root/.ssh/authorized_keys`
z odciskiem **klienta** na komputerze. Zachowaj też odcisk **serwera**
z `ssh-keygen -lf /etc/ssh/ssh_host_ed25519_key.pub` do porównania przy
połączeniu przez inny adres. Zachowaj te dane dla siebie.

Aby skonfigurować lub zmienić Wi-Fi przez SSH po kablu, wpisz kraj użytkowania
i nazwę swojej sieci. W obu poleceniach użyj tego samego kodu kraju. Przykład
dotyczy Polski. Hasło wpisz dopiero na żądanie, aby nie trafiło do historii.

```sh
iw reg set PL
printf 'PL\n' > /var/lib/tapofon-local/wifi-country
nmcli radio wifi on
nmcli device wifi list
nmcli --ask device wifi connect "NAZWA_SIECI"
nmcli device status
```

Aby poprawić hasło w istniejącym profilu, użyj `nmtui` i połącz się ponownie.
Przed odłączeniem kabla sprawdź drugą sesję SSH na adresie Wi-Fi.
W razie problemu przejrzyj prywatnie `journalctl -b -u tapofon-seed -u NetworkManager`.
Poprawny format profilu nie gwarantuje poprawności hasła.

## Automatyczna rejestracja w Tailscale

Wygeneruj osobny, krótkotrwały [Auth key](https://login.tailscale.com/admin/settings/keys)
dla każdego Pi. Wyłącz **Reusable** i **Ephemeral**. Jeśli wymagasz zatwierdzenia
nowych urządzeń, wybierz Pre-approved, o ile zasady sieci na to pozwalają, albo
zatwierdź urządzenie później w Machines. Przy włączonym Tailnet Lock uwzględnij
podpisywanie węzłów zgodnie z zasadami sieci. Kreator przyjmuje zwykły klucz
`tskey-auth-`. Nie podawaj klucza API ani sekretu klienta OAuth.
[Dokumentacja Tailscale](https://tailscale.com/docs/features/access-control/auth-keys)
opisuje terminy ważności, unieważnienie i zatwierdzanie.

Wybierz kreator przed startem albo wykonaj później `tapofon-setup tailscale`
jako root na Pi. Wklej klucz w ukrytym polu. Z zaufanego komputera po
weryfikacji klucza serwera możesz też przekazać go automatycznie przez SSH.

```sh
ssh -T -o IdentitiesOnly=yes -i ~/.ssh/id_ed25519 root@tapofon.local \
  tapofon-setup tailscale < "$HOME/.secrets/device.authkey"
```

Bez klucza usługa na nowym obrazie pozostaje wyłączona. Pi przekazuje
[ścieżkę do pliku przez tailscale up](https://tailscale.com/docs/reference/tailscale-cli/up)
i po niepowodzeniu ponawia próbę w tle po 60 sekundach. Oczekujący klucz
w `/var/lib/tapofon-local/tailscale/auth.key` może odczytać tylko root.
Po połączeniu lub przejściu do oczekiwania na zgodę administratora Pi usuwa
klucz, zapisuje znacznik rejestracji i zachowuje tożsamość węzła w
`/var/lib/tailscale`. Nie kopiuj tego stanu na drugi egzemplarz.

Sprawdź na Pi `tailscale status`, `tailscale ip -4` i
`journalctl -b -u tapofon-enroll`. Jeśli rejestracja się przedłuża, sprawdź
Internet, `timedatectl`, ważność klucza i zatwierdzenie urządzenia. Wygasły
klucz oczekujący wymień przez `tapofon-setup tailscale`. Po rejestracji
ważność węzła jest niezależna. Ponowną autoryzację wykonaj przez konsolę
Tailscale i zaufaną sesję w sieci lokalnej. Unieważnij niewykorzystane
klucze i usuń wycofane urządzenia.

W regułach tailnetu ogranicz dostęp do TCP 22 do zaufanych administratorów.
Przy domyślnie wyłączonym Tailscale SSH wykonaj poniższe polecenie na
uprawnionym komputerze. Podstaw adres Tailscale swojego Pi. Porównaj odcisk
klucza serwera z tym zapisanym w sieci lokalnej.

```sh
ssh -o IdentitiesOnly=yes -i ~/.ssh/id_ed25519 root@ADRES_TAILSCALE_PI
```

Domyślnie [OpenSSH](https://man.openbsd.org/sshd_config) weryfikuje ten sam
klucz w sieci lokalnej i na adresie Tailscale. Pi zachowuje lokalny DNS
dla TrueNAS, nie przyjmuje dodatkowych tras i nie działa jako router ani
węzeł wyjściowy.

## Opcjonalne Tailscale SSH

**Domyślnie wyłączone.** Po włączeniu [Tailscale SSH](https://tailscale.com/docs/features/tailscale-ssh)
usługa Tailscale obsługuje port 22 na swoim adresie IP. Reguły tailnetu
określają, kto może się zalogować i na jakie konto. Uprawniona osoba
może wejść **bez Twojego klucza OpenSSH**. Połączenia przez lokalny adres Pi
nadal wymagają wybranego klucza roota. Zachowaj go na wypadek utraty dostępu.

1. Sprawdź reguły sieci przed włączeniem funkcji. Ogranicz dostęp do TCP 22
   i regułę SSH do zaufanych osób i tego urządzenia. Zezwól na konto `root`
   tylko właściwemu administratorowi. Rozważ tryb `check` z ponownym
   uwierzytelnieniem. Przełącznik nie zmienia reguł tailnetu.
2. Zachowaj działającą sesję przez adres LAN. Po rejestracji wykonaj
   poniższe polecenia na Pi w tej sesji.

```sh
tapofon-setup tailscale-ssh on
tapofon-setup tailscale-ssh status
```

3. Na uprawnionym komputerze otwórz drugą sesję przez
   `tailscale ssh root@ADRES_TAILSCALE_PI`. Oba serwery używają różnych
   kluczy hosta. Każdą zmianę klucza sprawdź niezależnie. Polecenie
   `status` pokazuje ustawienie na Pi. Dostęp sprawdzasz próbą połączenia.
4. Przywróć OpenSSH na adresie Tailscale poleceniem
   `tapofon-setup tailscale-ssh off` **przez LAN**. Sprawdź wcześniejsze
   połączenie z kluczem. Zmiana może przerwać sesje przez tailnet. Usługa
   tailscaled zachowuje ustawienie po restarcie. Ponowna rejestracja jest zbędna.

Przy automatycznej rejestracji na pierwszym starcie dodaj `--tailscale-ssh`
do polecenia kreatora z `--tailscale` albo `--tailscale-file`. Przy rejestracji
przez SSH możesz użyć `tapofon-setup tailscale --ssh`. Przy wymianie oczekującego
klucza wybierz tę opcję ponownie. Pi zapisuje go tymczasowo pod nazwą
`auth-ssh.key` po włączeniu tej opcji lub `auth.key` domyślnie. Zasady usuwania
są takie same.
