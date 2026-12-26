# Skerry: dynamiczna wyspa na macOS

*Skerry* to mała skalista wysepka. W wyszukiwaniu nie znalazłem aplikacji na Maca o tej nazwie, ale nie sprawdzałem znaków towarowych. Odrzucone: Holm (zbyt ogólne), Islet i Atoll (zajęte).

## Konkurencja (26.12.2026, według stron producentów)

| | Cena | Muzyka | Pliki | Ekran blokady | Rozmowy |
|---|---|---|---|---|---|
| [NotchNook Pro](https://lo.cafe/notchnook) | 15 $ w promocji (zwykle 19 $) lub 3 $/mies. | tak, z tekstami | tak, AirDrop i konwerter | nie podano | nie podano |
| [Alcove 1.7](https://tryalcove.com) | 12,99 $ | nie podano na stronie głównej | nie podano | tak | nie podano |
| [DynamicLake 2](https://www.dynamiclake.com) | płatna | tak | tak, AirDrop i konwerter | nie podano | tak |
| [boring.notch](https://github.com/TheBoredTeam/boring.notch) | darmowa, otwarta | tak | tak, AirDrop | w planach | nie podano |
| **Skerry** | własna | tak | tak, AirDrop | tak | tak |

## Czym Skerry się wyróżnia

1. Wydajność: brak odpytywania w tle, wszystko na zdarzeniach systemu (wyjątek: historia kopiowania, domyślnie wyłączona), a animacje liczy WindowServer.
2. Ekran blokady, rozmowy i schowek w jednej aplikacji.
3. Dwie aktywności naraz: wyspa z rozmową i odrywająca się bańka z muzyką.

## Budowa

- `src/island.rs`: stan wyspy i zachowanie
- `src/scenes.rs`: wygląd każdego widoku
- `src/surface.rs`: okna i animacje, po jednym zestawie na ekran
- `src/layers.rs`: sprężyny, rozmycie, tekst i symbole na Core Animation
- `src/view.rs`: mysz, przeciąganie i dostępność
- `src/media.rs`, `helper/`: „teraz odtwarzane”. Od macOS 15.4 MediaRemote odpowiada tylko procesom Apple, więc biblioteka w Rust działa wewnątrz `/usr/bin/perl`.
- `src/system.rs`: zasilanie, niskie zużycie, skupienie, słuchawki, rozmowy, blokada
- `src/shelf.rs`: schowek na pliki (zapamiętuje położenie, nie kopiuje ani nie usuwa oryginałów)
- `src/levels.rs`: klawisze głośności i jasności
- `src/calendar.rs`, `src/lyrics.rs`, `src/clips.rs`, `src/claude.rs`, `src/update.rs`: spotkania, teksty, historia kopiowania, zgody Claude Code, aktualizacje
- `src/lock.rs`: okno nad ekranem blokady przez prywatne SkyLight

MediaRemote i SkyLight to prywatne API: aktualizacja macOS może je zepsuć, a Mac App Store takiej aplikacji nie przyjmie.

## Etapy

- [x] Okno, sprężyny, wtopienie w notch
- [x] Muzyka, zasilanie, niskie zużycie, skupienie, słuchawki, rozmowy
- [x] Schowek na pliki i AirDrop
- [x] Ekran blokady
- [x] Ikona, aktualizacje, minutnik, kalendarz, głośność i jasność, kilka ekranów, ustawienia
- [x] Teksty, losowo/powtarzaj/lubię, historia kopiowania, zgody Claude Code
- [ ] Developer ID i notaryzacja (płatne konto Apple Developer)
- [ ] Dzwoniące połączenie z nazwą kontaktu

## Sprawdzone trudne rzeczy

- **Powiadomienia:** oficjalnego API nie ma. Da się je odczytywać przez Dostępność z okna Centrum powiadomień, ale tytuł i treść przychodzą zlepione w jeden tekst, a układ zmienia się między wersjami macOS.
- **Aktywności na żywo z iPhone'a:** macOS sam pokazuje je na pasku menu. Nie znalazłem publicznego API, którym inna aplikacja mogłaby je odczytać.

## Uruchamianie

- `./bundle.sh` buduje `dist/Skerry.app`
- `cargo test --release` uruchamia testy jednostkowe
- `./e2e.sh` klika w prawdziwą wyspę (na ok. 25 s przejmuje mysz, schowek wersji testowej musi być pusty)
