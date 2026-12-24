# Przygotowanie biblioteki na TrueNAS

[English](library.md) · [Instalacja Pi](../README.pl.md) · [Serwis](maintenance.md)

Zacznij od jednego małego udziału SMB 3.1.1, np. `//nas.example/Tapofon`.
Osobne konto odtwarzacza powinno móc wyświetlać zawartość katalogów,
przechodzić przez nie i czytać pliki. Udział nazwij bez spacji. Pi zamontuje
go tylko do odczytu w `/srv/tapofon/nas`. W poleceniach zastąp początek
ścieżki udziału przez `nas/`. Nie twórz dodatkowego katalogu nas na TrueNAS.

## Przykładowy układ

```text
Tapofon/
├── Albumy/
│   └── Łąka/
│       ├── cover.jpg
│       ├── 01 - Świt.mp3
│       └── 02 - Wieczór.flac
├── Playlists/
│   └── Powrót.m3u8
└── Audiobooki/
    └── Podróż/
        ├── cover.jpg
        ├── 01 - Dom.flac
        └── 02 - Droga.flac
```

Specjalne znaczenie mają tylko dwie nazwy katalogów audiobooków. Katalogi
albumów i playlist możesz nazywać dowolnie. Spacje i polskie litery działają
w podkatalogach. Zachowaj dokładną pisownię i wielkość liter. Muzykę wgrywaj
na NAS z innego konta, które ma prawo zapisu.

| Ścieżka przypisana do karty | Co zagra |
| --- | --- |
| `nas/Albumy/Łąka` | Wszystkie zindeksowane utwory w tym katalogu i podkatalogach, w kolejności ścieżek |
| `nas/Albumy/Łąka/02 - Wieczór.flac` | Tylko ten utwór |
| `nas/Playlists/Powrót.m3u8` | Lista w podanej kolejności, z powtórzeniami |
| `nas/Audiobooki/Podróż` | Kolejne rozdziały od zapisanej pozycji, jeśli istnieje |

Sprawdzone formaty to MP3 i FLAC. Numeruj pliki jednakową liczbą cyfr,
np. `01`, `02`, `10` lub od `001` do `120`. Dla wydania wielopłytowego użyj
katalogów `CD 01`, `CD 02`. Pole Track nie zmienia kolejności. Jeśli w katalogu
znajduje się playlista, przypisanie całego katalogu wybierze znajdujące się
w nim pliki audio. Aby zachować własną kolejność, przypisz samą playlistę.

## Okładki i podpisy

1. Obok utworów umieść kwadratowy JPEG o dokładnej nazwie `cover.jpg`.
   Jeden plik wystarczy dla całego katalogu. Przy podziale na płyty włóż go
   do każdego podkatalogu z muzyką. Na początek polecamy 600 × 600 lub 1000 × 1000 px.
   Pi ma dziesięć sekund na jego odczytanie.
2. Jeśli zabraknie tego pliku albo odczyt zawiedzie, Pi spróbuje użyć pierwszego
   obrazu osadzonego w MP3 (ID3 APIC) lub FLAC. Osadź jedną przednią okładkę.
   Pi przycina obraz centralnie i tworzy miniaturę 128 × 128 RGB565. Gdy nie
   znajdzie poprawnej grafiki, panel pokazuje nutę. Muzyka może grać dalej.
3. Wypełnij pola Title, Artist i Album. Przy braku tytułu zobaczysz nazwę pliku.
   Pi korzysta z pierwszego wykonawcy, a w razie braku z AlbumArtist.
   Brakujące pola pozostają puste. Zapisuj tekst w formie Unicode NFC ze
   złożonymi polskimi literami. Limit wynosi 70 znaków na pole. Panel skraca
   napis do szerokości ekranu. Pozostałe nieobsługiwane znaki zastępuje spacja.

Na [panelu v2](https://github.com/sawicki-maciej/tapofon-panel/blob/main/README.pl.md)
pierścień pokazuje postęp bieżącego utworu. Czas dotyczy jednego pliku.
Numer oznacza miejsce w kolejce. Po obrocie na chwilę pojawia się głośność.
Starszy panel zachowuje sterowanie i tytuł z uproszczonymi literami. Po zmianie
okładki w trakcie odtwarzania wybierz muzykę z innego katalogu i wróć do
poprzedniej.

## Playlisty lokalne

Zapisz poniższy tekst jako `Playlists/Powrót.m3u8` w UTF-8. Działają rozszerzenia
.m3u i .m3u8. Najpierw usłyszysz drugi utwór, potem dwa razy pierwszy.

```text
#EXTM3U
../Albumy/Łąka/02 - Wieczór.flac
../Albumy/Łąka/01 - Świt.mp3
../Albumy/Łąka/01 - Świt.mp3
```

Każdy wiersz to ścieżka względem katalogu playlisty. Używaj ukośnika / bez
cudzysłowów. Puste wiersze i komentarze od # są pomijane. Dozwolone są BOM
UTF-8 i końce wierszy CRLF. Możesz używać .. w granicach udziału. Odtwarzacz
odrzuci adres URL, literę dysku, ścieżkę bezwzględną, kolejną playlistę,
katalog albo utwór spoza indeksu MPD. Maksymalnie 512 wpisów i 256 KiB.
Tapofon odczytuje listę przy każdym wyborze. Sam plik playlisty może być
niewidoczny w wyniku `mpc listall`.

## Audiobooki

Odtwarzacz zapamiętuje miejsce, gdy **wszystkie pliki** w kolejce pochodzą
z katalogu `Audiobooki/` lub `Audiobooks/` w głównym katalogu udziału.
Przypisz książkę do jednej karty. Działa też playlista takich rozdziałów.
Kolejka mieszana z muzyką zacznie się od początku. Zdjęcie karty pozostawia
odtwarzanie włączone. Aby odłożyć książkę, wciśnij pauzę i odczekaj dwie sekundy.

Usługa `tapofon-bookmarks` działa również bez panelu. Zapisuje rozdział
i sekundę lokalnie na Pi co około 10 sekund, przy zmianie rozdziału, pauzie,
zatrzymaniu i zmianie kolejki. Po przesunięciu palcem stare miejsce zostaje
zapisane, dopóki nowy rozdział nie pogra minuty albo do końca. Do tego czasu
karta wraca do starego miejsca. Przy rozdziałach krótszych niż minuta MPD musi
znać ich prawdziwą długość. Plik MP3 o zmiennej przepływności potrzebuje do tego
nagłówka, który doda `ffmpeg -i in.mp3 -c copy out.mp3`. Nagła utrata zasilania
może cofnąć ostatnich kilka sekund. Zatrzymanie w ostatnich dwóch sekundach ostatniego rozdziału
bez błędu MPD oznacza zakończenie książki. Następny wybór rozpocznie ją od
początku. Restart Pi sam nie uruchamia odtwarzania.

Zakładka jest powiązana z pełną uporządkowaną listą ścieżek. Dwie karty z tą
samą listą współdzielą pozycję. Zmiana kolejności lub nazw rozdziałów utworzy
nową listę. Dla innego nagrania tej samej książki utwórz nowy katalog.

## Indeksowanie i próba na Pi

Po `tapofon-setup` sprawdź prywatnie montowanie CIFS i widoczność plików przez
`tapofon-check`. Ten skrypt zwraca kod 0 również przy błędach.
**Aktualizuj indeks tylko przy dostępnym i zamontowanym udziale.**

```sh
mpc update --wait nas
mpc listall 'nas/Albumy/Łąka'
mpc volume 25
tapofon play 'nas/Playlists/Powrót.m3u8'
mpc -f '%file%' playlist
mpc status
```

Podstaw własne ścieżki. Zastąp przykładowe UID wynikami `tapofon scan`.
Ponowne przypisanie tego samego UID zastąpi poprzednie.

```sh
tapofon bind 00112233 'nas/Albumy/Łąka'
tapofon bind 11223344 'nas/Playlists/Powrót.m3u8'
tapofon bind 22334455 'nas/Audiobooki/Podróż'
systemctl start tapofon
systemctl is-active tapofon-bookmarks
```

Powtórz indeksowanie po zmianie plików audio lub ich metadanych. W ramach
próby zatrzymaj książkę pauzą w drugim rozdziale, odczekaj dwie sekundy,
wybierz muzykę i wróć do książki. Sprawdź rozdział i czas przez `mpc status`.
W publicznych zgłoszeniach pomiń nazwy prywatnych plików, UID, dane sieci
i pliki zakładek.
