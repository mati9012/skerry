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

1. Wydajność: brak odpytywania w tle, wszystko na zdarzeniach systemu, a animacje liczy WindowServer.
2. Ekran blokady, rozmowy i schowek w jednej aplikacji.
3. Dwie aktywności naraz: wyspa z rozmową i odrywająca się bańka z muzyką.

## Budowa

- `src/island.rs`: stan wyspy, układ i zachowanie
- `src/layers.rs`: sprężyny, rozmycie, tekst i symbole na Core Animation
- `src/view.rs`: mysz, przeciąganie i dostępność
- `src/media.rs`, `helper/`: „teraz odtwarzane”. Od macOS 15.4 MediaRemote odpowiada tylko procesom Apple, więc biblioteka w Rust działa wewnątrz `/usr/bin/perl`.
- `src/system.rs`: zasilanie, niskie zużycie, skupienie, słuchawki, rozmowy, blokada
- `src/shelf.rs`: schowek na pliki (zapamiętuje położenie, nie kopiuje ani nie usuwa oryginałów)
- `src/lock.rs`: okno nad ekranem blokady przez prywatne SkyLight

MediaRemote i SkyLight to prywatne API: aktualizacja macOS może je zepsuć, a Mac App Store takiej aplikacji nie przyjmie.

## Etapy

- [x] Okno, sprężyny, wtopienie w notch
- [x] Muzyka, zasilanie, niskie zużycie, skupienie, słuchawki, rozmowy
- [x] Schowek na pliki i AirDrop
- [x] Ekran blokady
- [ ] Dzwoniące połączenie z nazwą kontaktu
- [ ] Ikona, Developer ID i notaryzacja
- [ ] Minutnik, kalendarz, głośność i jasność

## Uruchamianie

- `./bundle.sh` buduje `dist/Skerry.app`
- `cargo test --release` uruchamia testy jednostkowe
- `./e2e.sh` klika w prawdziwą wyspę (na ok. 10 s przejmuje mysz, schowek wersji testowej musi być pusty)
