<p align="center"><img src="assets/icon.png" width="128" alt="Ikona Skerry"></p>

<h1 align="center">Skerry</h1>

<p align="center"><b>Dynamiczna wyspa na Maca, napisana w Ruście.</b><br>
1,5 MB na dysku, około 17 MB pamięci i sen, gdy nic się nie dzieje.</p>

<p align="center"><a href="https://github.com/mati9012/skerry/releases/latest">Pobierz</a> · <a href="README.md">English</a></p>

| Muzyka | Pliki |
|---|---|
| ![Muzyka](docs/pl/music.jpg) | ![Pliki](docs/pl/shelf.jpg) |
| **Kalendarz** | **Minutnik** |
| ![Kalendarz](docs/pl/calendar.jpg) | ![Minutnik](docs/pl/timer.jpg) |
| **Rozmowy i głośność** | **Zgody Claude Code** |
| ![Rozmowy i głośność](docs/pl/closed.jpg) | ![Zgody Claude Code](docs/pl/claude.jpg) |

Utwory, spotkania i pliki na zrzutach są zmyślone.

## Co potrafi

- **Muzyka** z każdego odtwarzacza, który zgłasza się do macOS: okładka, przewijanie, losowo, powtarzanie, polubienie i teksty zsynchronizowane z utworem. Przesuń palcami po wyspie, żeby zmienić piosenkę.
- **Rozmowy**: czas trwania, wyciszenie mikrofonu i powrót do aplikacji.
- **Dwie rzeczy naraz**: podczas rozmowy muzyka przenosi się do małej bańki obok wyspy.
- **Pliki**: upuść je na wyspę, wyciągnij później albo wyślij przez AirDrop. Oryginały zostają na swoim miejscu.
- **Kalendarz**: najbliższe spotkania z Kalendarza Apple, przypomnienie pięć minut wcześniej i przycisk „Dołącz” dla Meet, Zoom, Teams, Webex i Whereby.
- **Minutnik** z gotowymi czasami.
- **Głośność i jasność**, ładowanie, słaba bateria, niskie zużycie energii, tryb skupienia i słuchawki.
- **Ekran blokady**: muzyka i rozmowy są widoczne. Pliki, historia kopiowania i tytuły spotkań nie.
- **Wszystkie ekrany**, z notchem i bez.
- **Historia kopiowania**: domyślnie wyłączona, trzymana tylko w pamięci, pomija hasła oznaczone przez menedżery haseł.
- **Zgody Claude Code**: domyślnie wyłączone. Zezwalasz lub odmawiasz prosto z wyspy. Jeśli polecenie jest za długie, żeby pokazać je w całości, przycisku „Zezwól” nie ma.
- **Aktualizacje**: Skerry mówi, że jest nowa wersja, i daje przycisk. Sama niczego nie instaluje.

Interfejs jest po polsku lub angielsku, zależnie od języka systemu.

## Liczby

Pomiar na MacBooku z Apple M5 i macOS 27.2.1, wersja 0.2.1, 26 grudnia 2026. Oba procesy Skerry liczone są razem.

|  | Spoczynek | Gra muzyka |
|---|---|---|
| Procesor | 0,07% jednego rdzenia | 0,03% jednego rdzenia |
| Pamięć | 16,6 MB | 18,0 MB |
| Wybudzenia na sekundę | 0,1 | 0,6 |

|  | Skerry 0.2.1 | boring.notch 2.7.3 |
|---|---|---|
| Rozmiar aplikacji | 1,5 MB | 19,5 MB |
| Pamięć | około 17 MB | 72 MB |

To pojedyncze pomiary po 18–30 sekund na jednym Macu, więc traktuj je orientacyjnie. Animacje rysuje serwer okien macOS i jego praca nie jest wliczona w wynik procesora.

### Skąd ta lekkość

- **Rust bez środowiska uruchomieniowego**: jeden mały natywny program z optymalizacją całości przy łączeniu. Bez Electrona, bez przeglądarki w środku, bez SwiftUI.
- **Nic nie odpytuje systemu**: muzyka, zasilanie, rozmowy, głośność i pliki przychodzą jako zdarzenia. Jedyny wyjątek to historia kopiowania, bo macOS o niej nie powiadamia, i jest domyślnie wyłączona.
- **Animuje serwer okien**: sprężyny, rozmycie i equalizer trafiają raz do Core Animation, a aplikacja śpi, gdy się odtwarzają.
- **Mało części**: około 7000 linii razem z testami, a z zależności tylko powiązania z bibliotekami Apple i parser JSON.

## Porównanie

Według stron producentów z 26 grudnia 2026. „Nie podano” znaczy, że strona o tym nie mówi, a nie że funkcji brakuje.

|  | Cena | Muzyka | Pliki | Ekran blokady | Rozmowy |
|---|---|---|---|---|---|
| **Skerry** | darmowa | tak, z tekstami | tak, AirDrop | tak | tak |
| [NotchNook Pro](https://lo.cafe/notchnook) | 15 $ w promocji (zwykle 19 $) lub 3 $ miesięcznie | tak, z tekstami | tak, AirDrop i konwerter | nie podano | nie podano |
| [Alcove 1.7](https://tryalcove.com) | 12,99 $ | nie podano na stronie głównej | nie podano | tak | nie podano |
| [DynamicLake 2](https://www.dynamiclake.com) | płatna | tak | tak, AirDrop i konwerter | nie podano | tak |
| [boring.notch](https://github.com/TheBoredTeam/boring.notch) | darmowa, otwarty kod | tak | tak, AirDrop | w planach | nie podano |

Czego Skerry nie ma: konwertera plików, podglądu z kamery, notatek i powiadomień z innych aplikacji.

## Instalacja

Potrzebujesz macOS 14.4 lub nowszego i procesora Apple.

1. Pobierz plik `.dmg` z [najnowszego wydania](https://github.com/mati9012/skerry/releases/latest).
2. Otwórz go i przeciągnij Skerry do folderu Aplikacje.
3. Uruchom Skerry. macOS ją zablokuje, bo aplikacja nie jest notaryzowana przez Apple.
4. Wejdź w Ustawienia systemowe → Prywatność i ochrona, przewiń w dół i kliknij **Otwórz mimo to**.
5. Zezwól na kalendarz, jeśli chcesz widzieć spotkania.

Najedź na notch, żeby otworzyć wyspę. Pod zębatką są ustawienia, w tym uruchamianie przy logowaniu.

Żeby zaktualizować, pobierz nową wersję i podmień starą. macOS może ponownie zapytać o uprawnienia.

## Uprawnienia i prywatność

| Uprawnienie | Do czego | Kiedy |
|---|---|---|
| Kalendarz | najbliższe spotkania | pytanie przy pierwszym uruchomieniu |
| Dostępność | klawisze jasności, ukrycie systemowego paska głośności | tylko gdy włączysz |
| Pełny dostęp do dysku | odczyt, który tryb skupienia jest włączony | tylko gdy włączysz |

Nie ma konta, statystyk ani śledzenia. Z sieci korzystają dwie funkcje i obie można wyłączyć:

- **Teksty piosenek** wysyłają tytuł i wykonawcę do [lrclib.net](https://lrclib.net), gdy otworzysz widok muzyki.
- **Sprawdzanie aktualizacji** raz dziennie pyta GitHuba o najnowszą wersję.

Do ekranu blokady i odczytu granej muzyki Skerry używa prywatnych interfejsów macOS, więc aktualizacja systemu może je zepsuć.

## Budowanie

```bash
./bundle.sh
```

Aplikacja trafia do `dist/Skerry.app`. `cargo test --release` uruchamia testy jednostkowe. `./e2e.sh` klika w prawdziwą wyspę i na około 25 sekund przejmuje mysz.
