# Polish text, translated from the recovered Russian N70 baseline.
#
# STATE: draft. This is a machine translation of the recovered Russian
# baseline in `ru.ftl` and no native speaker has reviewed it, so the locale is
# development- and preview-only until it is promoted to release. Key coverage,
# Fluent variable signatures, line structure, and the per-line edge whitespace
# of the original are preserved slot for slot, and the completeness gates in
# `crates/stalker-content/src/localization.rs` hold it to that.
#
# The Russian baseline is regenerated from the glyph tables by
# `tools/corpus/decode_localization.py`; this file is hand-authored against it.
#
# The text is written in correct Polish orthography, diacritics included, and
# deliberately so: no recovered bitmap font can draw them, and stripping them
# to fit the atlas would hide that behind text that merely looks wrong. The
# Russian atlas draws none of `ą ć ę ł ń ó ś ź ż`; the Czech atlas draws `ó`
# and nothing else Polish needs. The per-language font cut in
# `crates/stalker-content/src/fonts.rs` supplies the missing letterforms at
# export time.

legacy-text-1 = menu
legacy-text-2 = ok
legacy-text-3 = tak
legacy-text-4 = nie
legacy-text-5 = nie
legacy-text-6 = wstecz
legacy-text-7 = anuluj
legacy-text-8 = zapisz
legacy-text-9 = zacznij
legacy-text-10 = wybierz
legacy-text-11 = wczytaj
legacy-text-12 = zapisywanie...
legacy-text-13 = zapisano
legacy-text-14 = nowe ustawienia?
legacy-text-15 = wyjść z gry ?
legacy-text-16 = nadpisać?
legacy-text-17 = wiadomość
legacy-text-20 = kontynuuj
legacy-text-21 = nowa gra
legacy-text-22 = wczytanie gry
legacy-text-23 = ustawienia
legacy-text-24 = pomoc
legacy-text-25 = o grze
legacy-text-26 = więcej gier
legacy-text-27 = wyjście
legacy-text-28 = zacząć nową grę?
legacy-text-30 =
    Pomoc.
    Sterowanie:
    Klawisz funkc.1 - wyjście do menu.
    Klawisz funkc.2 - zmiana broni.
    1 - przeładować broń.
    2,góra - przesunięcie celownika w górę.
    3 - szybka apteczka.
    4,lewo - przesunięcie celownika w lewo.
    5,wybór - ogień, potwierdzenie akcji.
    6,prawo - przesunięcie celownika w prawo.
    8,dół - przesunięcie celownika w dół.
    0 - wrócić z powrotem.
    {"#"} - celownik optyczny (jeśli dostępny).
legacy-text-31 = oto jesteśmy
legacy-text-32 = wyjść z aplikacji?
legacy-text-33 = wyjść z gry?
legacy-text-34 = włączyć dźwięk?
legacy-text-35 = Lista graczy jest pełna. Usuń jakiś wpis.
legacy-text-36 = zapisywanie
legacy-text-37 = menu
legacy-text-38 = mapa
legacy-text-39 = poziom:{"  "}
legacy-text-40 = pauza
legacy-text-41 = wczytywanie
legacy-text-42 = dźwięki
legacy-text-43 = wibra
legacy-text-44 = wyczyścić rekordy?
legacy-text-45 = nadpisz
legacy-text-46 = pusto
legacy-text-47 = zapisz
legacy-text-48 = dialog
legacy-text-49 = handel
legacy-text-50 = ekwipunek
legacy-text-51 = postać
legacy-text-52 = wyjście
legacy-text-53 = pauza
legacy-text-54 = wstecz
legacy-text-55 = misja
legacy-text-56 = mapa
legacy-text-57 = powrót
legacy-text-58 = menu główne
legacy-text-59 = wyjść z aplikacji
legacy-text-60 = aąbcćdeęfghijklłmnńoóprsśtuwyzźż{" "}
legacy-text-61 = wł.
legacy-text-62 = wył.
legacy-text-64 = kg
legacy-text-65 = kg/
legacy-text-66 = {"\u0024"}
legacy-text-67 = +
legacy-text-68 = celność:
legacy-text-69 = obrażenia:
legacy-text-70 = szybkostrzelność:
legacy-text-71 = ochrona przed kulami:
legacy-text-72 = ochrona przed radiacją:
legacy-text-73 = ochrona przed anomaliami:
legacy-text-74 = zdrowie:
legacy-text-75 = siła:
legacy-text-76 = %
legacy-text-77 = punkty:{"   "}
dialogue-line-78 = -Hej, Kalosz, patrz - żółtodziób przylazł! Czego ci tu trzeba, żółtodziobie?
dialogue-line-79 = -Szukam swojego kumpla. Zdrowy, nieogolony, blizna przez całą mordę, uzbrojony. Widziałeś, nie?
dialogue-line-80 = Widziałem, nie widziałem, wielu widziałem. Mówię ci, tu takich niemało   brodatych, z bliznami.  A bez broni, żółtodziobie, tu nikt nie chodzi. Więc czego ci trzeba, żółtodziobie?
dialogue-line-81 = - Masz radio?
dialogue-line-82 = -Radio? Jasne żółtodziobie, dla ciebie wszystko. Podaruję ci je. Tylko ty, żółtodziobie, też będziesz musiał coś podarować mnie.{" "}
dialogue-line-83 = -Wykładaj.
dialogue-line-84 = -A tu nie ma o czym gadać. Idziesz na szosę, jest na północy, kropisz drani, którzy tam  siedzą, i radio twoje.{" "}
dialogue-line-85 = -Zgoda.
dialogue-line-86 = -Zgoda!{" "}
dialogue-line-87 = -Po co ci to?
dialogue-line-88 = -Widzisz, w czym rzecz, żółtodziobie. Dranie, którzy tam siedzą, po prostu przeszkadzają mi handlować. Jak ich nie będzie -  to będę mógł każdemu, zupełnie bezinteresownie, darować radio. I wtedy w Zonie, przyjacielu, przestaną ginąć tacy dobrzy i wspaniali żółtodzioby jak ty. Rozumiesz mnie?{" "}
dialogue-line-89 = -Wszystkiego dobrego. Znalazł idiotę.
dialogue-line-90 = - Hej, żółtodziobie! To przecież Zona.{" "}
dialogue-line-91 = -Tak, żółtodziobie?
dialogue-line-92 = -Czego tam chciałeś za radio?
dialogue-line-93 = -Mówię ci, idziesz na szosę, jest na północy, kropisz drani, którzy tam siedzą i radio twoje.
dialogue-line-94 = -Zgoda.
dialogue-line-95 = -Zgoda!{" "}
dialogue-line-96 = -Po co ci to?
dialogue-line-97 = -Widzisz, w czym rzecz, żółtodziobie. Dranie, którzy tam siedzą, po prostu przeszkadzają mi handlować. Jak ich nie będzie to będę mógł każdemu, zupełnie bezinteresownie, darować radio. I wtedy w Zonie, przyjacielu, przestaną ginąć tacy dobrzy i wspaniali żółtodzioby jak ty. Rozumiesz mnie?
dialogue-line-98 = -Wszystkiego dobrego. Znalazł idiotę.
dialogue-line-99 = -Hej, żółtodziobie! To przecież Zona.{" "}
dialogue-line-100 = -Ale nie, nic z tego.{" "}
dialogue-line-101 = {""}
dialogue-line-102 = -Jak tylko, tak zaraz, żółtodziobie. Jak tylko, tak zaraz.{" "}
dialogue-line-103 = -Wiesz, żółtodziobie, nie jesteś taki zielony, jakim chcesz się wydawać.
dialogue-line-104 = -Moje radio.
dialogue-line-105 = -Tak, zgadza się, radio  Rzecz w tym, żółtodziobie, że musisz zrobić jeszcze coś, jeśli chcesz je dostać{" "}
dialogue-line-106 = -Na przykład?
dialogue-line-107 = -Parę dni temu poprosiłem swojego dobrego przyjaciela, Gwizdka, żeby znalazł pewną bardzo drogą mojemu sercu błyskotkę    Księżycowe światło  się nazywa. No i coś długo Gwizdka nie ma. A bez błyskotki nie można, nijak nie można, żółtodziobie.
dialogue-line-108 = -Gdzie to miejsce?
dialogue-line-109 = -Dawaj PDA, pokażę.
dialogue-line-110 = - Zrobi się, Rdzawy.{" "}
dialogue-line-111 = -Jak wrócę, Rdzawy, chcę dostać swoje radio. I tym razem bez żartów.{" "}
dialogue-line-112 = -Wiesz, Rdzawy, pomyślałem sobie, a może strzelę ci w łeb i razem zobaczymy, co z tego wyjdzie.
dialogue-line-113 = -To głupie, żółtodziobie, i zaraz ci wytłumaczę dlaczego. Widzisz, dobrzy ludzie w Zonie będą beze mnie dużo tracić. I sztuka w tym, żółtodziobie, że mogą się bardzo mocno obrazić. Rozumiesz, o czym ci teraz gadam? Dlatego, póki jestem dobry łap swoje radio i spadaj stąd, żółtodziobie, spadaj.{" "}
dialogue-line-114 = -Czemu po prostu nie oddasz mi radia?
dialogue-line-115 = -Bo to Zona, żółtodziobie.
dialogue-line-116 = -Robimy, robimy.
dialogue-line-117 = -Tak, żółtodziobie.
dialogue-line-118 = -Znalazłem chłopaka. Żyje i niedługo wróci.{" "}
dialogue-line-119 = - Zuch, żółtodziobie! Oto twoje radio.{" "}
dialogue-line-120 = -Znalazłem chłopaka. Nie żyje.
dialogue-line-121 = -To wszystko wspaniale żółtodziobie. Gdzie moja błyskotka?
dialogue-line-122 = -Oto ona. Gdzie moje radio?
dialogue-line-123 = -Zuch żółtodziób! Oto twoje radio!{" "}
dialogue-line-124 = -Wiesz, nie znalazłem jej. A teraz daj mi moje radio.
dialogue-line-125 = -Źle, żółtodziobie, bardzo źle. Dobra. Oto twoje radio. Wszystkiego dobrego.{" "}
dialogue-line-126 = -Spadaj, żółtodziobie, spadaj.{" "}
dialogue-line-127 = -Tak, o co chodzi?
dialogue-line-128 = -Szukam swojego kumpla. Zdrowy, nieogolony, wielka blizna na twarzy, uzbrojony. Widziałeś takiego?
dialogue-line-129 = -Chłopie, tu wszyscy tacy są. I wszyscy przychodzą i odchodzą.{" "}
dialogue-line-130 = -Co się tu dzieje?
dialogue-line-131 = -Tu? Dzieje? Dobór naturalny się tu dzieje, chłopie. Najprawdziwszy dobór naturalny. Małego zjada duży. Dużego zjada bardzo duży. I tak dalej. Arytmetyka prosta, chłopie. Dam ci absolutnie darmową i dlatego bezcenną radę, taszcz ze sobą jak najwięcej wszystkiego przydatnego. Zwłaszcza apteczek i naboi.
dialogue-line-132 = -Mógłbyś mi trochę opowiedzieć o Zonie?
dialogue-line-133 = -A co o niej opowiadać? Suka jest i tyle. Zona sama w sobie to bardzo niebezpieczna sztuczka. Wszystkie te anomalie, radiacje i inne paskudztwo. Ale to nie  problem, jeśli wiesz, jak z tym walczyć. Niezastąpiona rzecz w Zonie - to kompleks antyradiacyjny. Z nim czujesz się jak na pikniku. Serio! Chodzisz, spacerujesz, i cała Zona ci niestraszna! Poza tym, wystarczającą ilość tych antyradiacyjnych diabelstw można znaleźć po prostu w sąsiednich pokojach. Kiedyś dobrzy stalkerzy je tam zostawiali, żeby niepotrzebnie ze sobą nie taszczyć. Ale czas leci, a dobrych stalkerów jest coraz mniej i mniej.
dialogue-line-134 = -A co z tymi wszystkimi magicznymi artefaktami?
dialogue-line-135 = -T-t-t-t-t-t...
dialogue-line-136 = -Co?
dialogue-line-137 = -T-t-t... T-ty w ogóle rozumiesz, co się tu-tu-tutaj dzieje? Myślisz, że jaki tu przyszedł, taki stąd i wy-wy-wy-wyjdziesz?
dialogue-line-138 = -To znaczy?
dialogue-line-139 = -S-s-s-sensu nie ma! I b-b-być nie może!
dialogue-line-140 = -Możesz mi ludzkim językiem wytłumaczyć, co chcesz powiedzieć?
dialogue-line-141 = -Ja t-t-t-też! Też myślałem, że p-p-p-przyjdę tu, łupu nazbieram i zażyję, jak ci w-w-w-wszyscy! Ci tłuściochy z czarnymi w-w-walizkami! N-n-n-nie! To przecież Z-z-z-zona! Tu szczęścia nie d-d-dają temu, kto go chce. T-t-t-tu wszystko trudniejsze! Wszystko na nic.
dialogue-line-142 = -Najpierw naucz się mówić, małpo.{" "}
dialogue-line-143 = -Wszystko na nic. Wszystko.{" "}
dialogue-line-144 = -Ciszej!
dialogue-line-145 = -O co chodzi?
dialogue-line-146 = -No ciszej, mówię! Słyszysz? Słyszysz, jak tu cicho? To najcichsze miejsce na świecie. Było. Był tu kwietnik, bardzo piękny, ale wydeptał go pewien Stalker.
dialogue-line-147 = -Jak się nazywał? Kto to?
dialogue-line-148 = -Jeżozwierz się nazywał. Wydeptał i uciekł. Boże, po co człowiekowi deptać kwiaty? To jak trzeba wszystko znienawidzić? A ja go za nauczyciela miałem. On mi oczy otworzył, rozumiesz?
dialogue-line-149 = -Nie bardzo.
dialogue-line-150 = -Stało się z nim coś. Załamał się. Latami ludzi do Zony wodził. A potem przestał.
dialogue-line-151 = -A dawno odszedł?
dialogue-line-152 = - Powiesił się. Nie tego Stalkera szukasz. Ten Stalker, którego szukasz, odszedł stąd w środku nocy. I nawet nie zauważyliśmy, jak go nie stało. Szczerze mówiąc, nikt nie pamięta, jak się tu pojawił.
dialogue-line-153 = -Dawaj PDA. Proszę. Idź tutaj - to baza bandytów. Tam na pewno coś musi być.
dialogue-line-154 = -Dzięki, idę.
dialogue-line-155 = -Czego?
dialogue-line-156 = -Dzięki, Kalosz.
dialogue-line-157 = -Na zdrowie!{" "}
dialogue-line-158 = -Hej, ty! Tak, tak, ty! Głuchy jesteś? Do ciebie mówię! Chodź tu! Tu chodź, powiedziałem! Słuchaj, mam tu dziurę w płucach - krwi galon wyciekło. Nie wiem, ile jeszcze pociągnę bez apteczki. Wszystkiego, czego chcesz, proś, tylko daj apteczkę.
dialogue-line-159 = -Masz Księżycowe światło?
dialogue-line-160 = -Tak, do diabła, mam! A teraz daj mi tę przeklętą apteczkę!
dialogue-line-161 = -Dobra, trzymaj. Artefakt oddasz Rdzawemu.
dialogue-line-162 = -Tak! Koniecznie!{" "}
dialogue-line-163 = -Wybacz człowieku. Ale nie mam apteczki.
dialogue-line-164 = -Cholera! Cholera!!! Bądź przeklęty! Bądź przeklęty, gnido!!!{" "}
dialogue-line-165 = -Hej, hej, spokojnie, chłopie, spokojnie ci mówię! Oto moja spluwa, odłożę ją na bok. Nie będziemy się gryźć, będziemy rozmawiać. Zrozumiałeś mnie?
dialogue-line-166 = -Gdzie on jest?
dialogue-line-167 = -Powiem ci. Tylko spokojnie, bez nerwów. Na luzie. Człowiek, którego szukasz, przechodził tu niedaleko. Od razu go zapamiętałem, duży taki, blizna na mordzie, dobra pukawka. Szedł w stronę obozu stalkerów niedaleko. Wszystko okej, prawda?
dialogue-line-168 = -Wszystkiego dobrego.{" "}
dialogue-line-169 = -Czego chcesz?
dialogue-line-170 = -Mógłbyś mi trochę opowiedzieć o Zonie?
dialogue-line-171 = -Rozumiesz, w czym rzecz, mogę wszystko. Ale to  wszystko  tylko za pieniądze. Mogę ci opowiedzieć o naszych najbliższych gorących kurortach i jak się na nich opalać - tylko 50 dolców za kawałek Zony. Mamy tu magazyn, leśną drogę,  zielony kanał . Co cię konkretnie interesuje?
dialogue-line-172 = -Interesuje mnie magazyn.
dialogue-line-173 = -Dobry kawałek. Kiedyś w magazynie była duża ilość kałachów, rozebrali prawie wszystko. Jedna banda się tam kręci, spluwy mają niezłe, ale ty chyba sam strzelać umiesz.{" "}
dialogue-line-174 = -Interesuje mnie leśna droga.
dialogue-line-175 = -Prosta strefa. Na drodze banda się zaczaiła, parę osób raptem, ale z kałachami. Nie sądzę, żebyś miał z nimi problemy.
dialogue-line-176 = -Interesuje mnie  zielony kanał .
dialogue-line-177 = -Trudny kawałek. Dużo dobrze uzbrojonych stalkerów i najemników. Duża ilość anomalii i radiacji - więc weź ze sobą kompleks antyradiacyjny, a najlepiej całe dwa. Na poziomie jest parę artefaktów, więc nie przegap.{" "}
dialogue-line-178 = -Dzięki. Kiedy indziej.{" "}
dialogue-line-179 = -Szukam swojego kumpla. Wysoki stalker, wielka blizna na twarzy. Powinien tu przechodzić. Nie widziałeś go?
dialogue-line-180 = -U Bati zapytaj. On tu u nas pilnuje tych, co się pojawiają i co znikają.{" "}
dialogue-line-181 = -Wszystkiego dobrego.{" "}
dialogue-line-182 = -Słyszysz? Tu jednego najemnika załatwili? Nie potrzebujesz kamizelki?
dialogue-line-183 = -Tak. A co za nią chcesz?
dialogue-line-184 = -Nic wielkiego. Rozprawić się z parą bandziorów na leśnej drodze i kombinezon twój. Dawaj, pokażę ci na twoim PDA. Proszę.
dialogue-line-185 = -Ja właściwie szukam swojego kumpla. Wysoki stalker, wielka blizna na twarzy. Powinien tu przechodzić. Nie widziałeś go?
dialogue-line-186 = -Kogo? Gordona czy co? Nie, dawno go nie widziałem.
dialogue-line-187 = -Nie, dzięki.
dialogue-line-188 = -Tak?
dialogue-line-189 = -Czego tam chciałeś, żebym zrobił?
dialogue-line-190 = -Rozpraw się z parą bandziorów na leśnej drodze, i kombinezon najemnika - twój.{" "}
dialogue-line-191 = -Przysłużyłeś mi się, dzięki. Jak umawialiśmy się - kombinezon twój.{" "}
dialogue-line-192 = -Dzięki za pomoc, Stalkerze.
dialogue-line-193 = -Hej, synku! Chodź no tu. Nie bój się, batia dzieciaka nie skrzywdzi. Chciałem cię o coś zapytać. A co ty tu robisz?
dialogue-line-194 = -Szukam swojego kumpla.
dialogue-line-195 = -A cóż to? Zgubiłeś się czy jak? Dobra, nie kwaś. Wiem ja, dokąd twój kumpel ruszył.
dialogue-line-196 = -Dokąd?
dialogue-line-197 = -No patrz, synku, z przyjemnością ci pomogę. Ale i ty będziesz musiał mi pomóc. Moim chłopakom bateria potrzebna. Zdobędziesz - powiem ci, dokąd potopał twój kumpel. Albo, jeśli ci nieciekawe takimi sprawami się zajmować, zostaw 500 dolców na nowy ekspres. Co wybierasz?{" "}
dialogue-line-198 = -Mów gdzie bateria.
dialogue-line-199 = -Dawaj swoje PDA. Proszę. Bateria tutaj.
dialogue-line-200 = -Lepiej zrzucę się na wasz ekspres.
dialogue-line-201 = -Kumpel twój ruszył w stronę Agropromu. Tłumaczyłem, że to zgniła sprawa   dużo anomalii i wysoki poziom radiacji. Ale jemu to było wszystko jedno. Mówił, że musi tam i tyle. Poradziłem mu iść przez tunele komunikacyjne, łączące jeden dawno porzucony obiekt wojskowy z Agropromem. Więcej twojego kumpla nie widzieliśmy. Dawaj swoje PDA, pokażę.
dialogue-line-202 = -Innym razem.
dialogue-line-203 = - Synku, i tak nie masz gdzie się podziać.
dialogue-line-204 = -O co chodzi? Gdzie bateria?
dialogue-line-205 = -Wiesz, rozmyśliłem się. Lepiej zrzucę się na wasz ekspres.
dialogue-line-206 = -Też racja. Kumpel twój ruszył w stronę Agropromu. Tłumaczyłem, że to zgniła sprawa - dużo anomalii i wysoki poziom radiacji. Ale jemu to było wszystko jedno. Mówił, że musi tam i tyle. Poradziłem mu iść przez tunele komunikacyjne, łączące jeden dawno porzucony obiekt wojskowy z Agropromem. Więcej twojego kumpla nie widzieliśmy. Dawaj swoje PDA, pokażę.
dialogue-line-207 = -Pracuję, batiu, pracuję.
dialogue-line-208 = -Zdobyłeś baterię?
dialogue-line-209 = -Oto ona, trzymaj.
dialogue-line-210 = -Kumpel twój ruszył w stronę Agropromu. Tłumaczyłem, że to zgniła sprawa - dużo anomalii i wysoki poziom radiacji. Ale jemu to było wszystko jedno. Mówił, że musi tam i tyle. Poradziłem mu iść przez tunele komunikacyjne, łączące jeden dawno porzucony obiekt wojskowy z Agropromem. Więcej twojego kumpla nie widzieliśmy. Dawaj swoje PDA, pokażę.
dialogue-line-211 = -Wiesz, rozmyśliłem się. Lepiej zrzucę się na wasz ekspres.{" "}
dialogue-line-212 = -Też racja. Kumpel twój ruszył w stronę Agropromu. Tłumaczyłem, że to zgniła sprawa - dużo anomalii i wysoki poziom radiacji. Ale jemu to było wszystko jedno. Mówił, że musi tam i tyle. Poradziłem mu iść przez tunele komunikacyjne, łączące jeden dawno porzucony obiekt wojskowy z Agropromem. Więcej twojego kumpla nie widzieliśmy. Dawaj swoje PDA, pokażę.
dialogue-line-213 = -Synku, nie kwaś. Kawki się lepiej napij.{" "}
dialogue-line-214 = -Kawki?
dialogue-line-215 = -Wiesz coś o grupie naukowców, pracujących w Zonie?
dialogue-line-216 = -Poważne sprawy cię interesują, synku, co? Dawaj swoje PDA. Proszę. Tam ci opowiedzą o wszystkich tych grupach, projektach i reszcie bzdur. Kawki na drogę się napijesz?{"  "}
dialogue-line-217 = -Innym razem.
dialogue-line-218 = -Cholera! A ja cię już w myślach pochowałem.
dialogue-line-219 = -Winien Kapitanie. Długo ramy zbierałem. Wy głównie oczu nie zamykajcie. Macie zadrapanko, jak widzę, niewielkie. Bzdura. Dajcie ja wam...
dialogue-line-220 = -Zabierz te ręce ode mnie! Żeby cię diabli! Za późno, żeby cię! Za późno! Lepiej zamknij usta i słuchaj tego, co ci teraz powiem. Zakładano, że kiedy tu przylecimy, naszym głównym zadaniem będzie ewakuować naukowca. Ale teraz... przeklęta komenda, żeby ją! Wszystkich chłopaków położyli przez jakąś gnidę! Cholera... On za dużo wie. Jeśli trafi do tych, cholera wie skąd wziętych najemników... Naukowca trzeba zabić. Manikowskiego trzeba zlikwidować! Daj mi to ustrojstwo, pokażę gdzie on jest. Proszę! Tutaj.
dialogue-line-221 = -Rozkaz zrozumiałem, Kapitanie. Co dalej?
dialogue-line-222 = -Co ty, całkiem zgłupiałeś? Żywo do tego Einsteina! Żywo, powiedziano ci! I to, jeśli nagle - pozdrów moich.
dialogue-line-223 = -Zrobi się, Kapitanie.
dialogue-line-224 = -Stop - stop - stop! Proszę, nie strzelajcie do mnie! Muszę wam coś powiedzieć! Wszystko wcale nie tak, jak sobie wyobrażacie! Zona już wcale nie ta, co była kiedyś! Wszystko się zmieniło! No, jak wam to wytłumaczyć? Ona... ona rośnie! Zona rośnie! Rozpełza się, jak jakieś bagno! Zupełnie niewiele zostało! I tyle! Zoną po prostu stanie się cała planeta. Uwierzcie mi, proszę! Przecież prawdę wam mówię! Przecież tak nie można! Przecież im to się po prostu opłaca! Wszystkie te artefakty i reszta. Całe to grzebanie w otwartych wrzodach. Cała ta nauka, całe to badanie - to wszystko tylko biznes. Oni wiedzą, że jeśli to wszystko zostanie ujawnione, Zonę po prostu odizolują. A dla nich to finansowa katastrofa. Nasza grupa badawcza długo badała problem drugiej katastrofy. Istnieje jakiś tajny projekt. Możliwe, że działalność uczestników tego projektu jest przyczyną powstania Zony. Musicie mi pomóc. I tak nie macie wyboru. Zabiją was po prostu za to, że wiecie więcej niż trzeba!
dialogue-line-225 = -Nie wiem. Może i prawdę mówisz. Tylko to nie moja prawda. Trup z ciebie, krótko mówiąc.
dialogue-line-226 = -Jak mogę ci pomóc?
dialogue-line-227 = -Musicie spotkać się z moim asystentem Kajzanowskim. Można go znaleźć w kryjówce stalkerów. Dajcie, pokażę wam. Proszę. On jest tutaj.
dialogue-line-228 = -Jesteś tu nikim, zrozumiałeś? Przyszedłeś nikim i odejdziesz nikim! Zrozumiałeś? Ale Pasta ci pomoże! Za 600 dolców zrobię ci, głupku, taki trening, jaki żadnym okularnikom ze zbrojeniem się nie śnił! Zrozumiałeś mnie?! To dawaj pieniądze, jasne?!
dialogue-line-229 = -Jasne. Oto pieniądze.
dialogue-line-230 = -A teraz słuchaj mnie uważnie i rób to, co mówię! Usta trzymaj zamknięte. Powtarzaj za mną: hop-siup-hop...Powiedziałem, łajzo, usta trzymaj zamknięte!!! Żeby cię! Co ty, tępy jesteś czy jak?! Dawaj, dawaj, mówię!!! Hop-siup, głupku, hop-siup, żeby cię... Nie, no tępy jesteś, mówię ci! To jakim debilem trzeba być, żeby skakać i ciągle padać na tyłek?! Ciebie pytam!!! Wstał! Hop-siup-hop-siup! Jeszcze... jeszcze... jeszcze. Wszystko! Wszystko, mówię, idioto! Teraz żadne zbrojenie ci niestraszne. Wolny!
dialogue-line-231 = -Innym razem.
dialogue-line-232 = -Nie zrozumiałem? Co ty, głupi jesteś czy jak? Spadaj stąd, jasne?!{" "}
dialogue-line-233 = -Hop-siup, głupku! Hop-siup, żeby cię!
dialogue-line-234 = -A co takiego? Co się właściwie dzieje? Jakieś niejasności wprost same. W ogóle! No, po prostu w ogóle! Ty mnie rozumiesz?
dialogue-line-235 = -Właściwie nie.
dialogue-line-236 = -No, przecież tłumaczę ci! Co? Niejasne? Całkiem bieda! Siedzę ze swoimi, a tu BACH-BACH!!! Nawet nie zrozumiałem, kto we mnie wali! Co? Za co? Niejasne w ogóle! Rozumiesz?
dialogue-line-237 = -Ale nie. Nie bardzo.
dialogue-line-238 = -No co? Byli moi coś nie tak zrozumieli, albo ja coś nie tak powiedziałem! No, po prostu w ogóle! Wziąć i strzelać do mnie! Za co?
dialogue-line-239 = -Chcesz, żebym ci pomógł?
dialogue-line-240 = -Co? Mnie? Pomóc? No, pomóż! Przyjdź do nich i powiedz, że nic nie robiłem, i oni coś nie tak zrozumieli! Powiedz im to. A ja ci pokażę, gdzie oni są!
dialogue-line-241 = -Dobrze. Zrobię to.{" "}
dialogue-line-242 = -Sam pójdziesz. Powodzenia.
dialogue-line-243 = -A co takiego?
dialogue-line-244 = -Słyszysz ty, mordo! Twoi przyjaciele mnie napadli!
dialogue-line-245 = - Co? Nic nie wiem! I ciebie pierwszy raz widzę! Biełomor nic złego nigdy nie robił i nie mógł nigdy zrobić. A co? Nieprawda?
dialogue-line-246 = -Głupi jesteś, Biełomor. Diabli z tobą.
dialogue-line-247 = -A co? Nic nie wiem!
dialogue-line-248 = -Powiedz-powiedz!{" "}
dialogue-line-249 = -Robótka potrzebna, stalkerze?
dialogue-line-250 = -Zależy jaka.
dialogue-line-251 = -Dwa tysiące dolców za dysk, schowany w kanale.
dialogue-line-252 = -Dwa tysiące? To rozumiem. Gdzie ten kanał?
dialogue-line-253 = -Dawaj pokażę. O tutaj.
dialogue-line-254 = -Mało, człowieku, mało.
dialogue-line-255 = -Głupi, jak Boga kocham.
dialogue-line-256 = -Gdzie mój dysk, stalkerze?
dialogue-line-257 = -Poczekaj no trochę!
dialogue-line-258 = -No co? Zdobyłeś dysk?
dialogue-line-259 = -Tak, trzymaj. Teraz moje dwa tysiące.
dialogue-line-260 = -Tak, tak! Oczywiście! Proszę, trzymaj! Dzięki, stalkerze. Wielkie dzięki.
dialogue-line-261 = -Tak? Słucham.
dialogue-line-262 = -Pozdrowienia od Manikowskiego. Co opowiesz?
dialogue-line-263 = -W jakim sensie pozdrowienia?
dialogue-line-264 = -Ku-ku w sensie! Masz 5 sekund, zanim wyciągnę pukawkę, żeby opowiedzieć wszystko to, czego mi nie powiedział Manikowski.
dialogue-line-265 = -Właśnie wróciłem z Agropromu. Manikowski mi powiedział, że muszę się z tobą spotkać. Mów.
dialogue-line-266 = -A tu wszystko bardzo proste, panie stalkerze. Nasze wczorajsze wyobrażenia o Zonie są błędne. Wszystkie te teorie o katastrofach atomowych, odwiedzinach kosmitów - niczego z tego nie ma. Byłoby zbyt ciekawie, gdyby zdarzyło się coś takiego. Ale, niestety! Świat jest nieznośnie nudny. Ani duchów, ani latających talerzy, niczego z tego być nie może. Zona - to dzieło rąk ludzkich! Celowe dzieło. I rządzą nią żeliwne prawa, i prawa te, niestety, nie są łamane. Oj, przepraszam, dzwonią do mnie... Tak? Co - co? Jak napadli? Odbiór! Odbiór!!!
dialogue-line-267 = -Co się stało?
dialogue-line-268 = -Jak to co?! Na naszą grupę badawczą napadli! To się po prostu w głowie nie mieści! Panie stalkerze... jeśli dobrze pana rozumiem, chce pan opuścić Zonę. Proponuję quid pro quo. Pan pomaga mi uporać się z zaistniałą sytuacją, ja pomagam panu opuścić Zonę.{" "}
dialogue-line-269 = -Co chcesz, żebym zrobił?
dialogue-line-270 = -Proszę pana o uporanie się z zaistniałą sytuacją w kryjówce drugiej grupy. Pokażę panu, gdzie to jest. Proszę.
dialogue-line-271 = -Zaraz będę.
dialogue-line-272 = -O co chodzi? Co się stało?
dialogue-line-273 = -O co mnie prosiłeś?
dialogue-line-274 = -Proszę pana o uporanie się z zaistniałą sytuacją w kryjówce drugiej grupy. Pokażę panu, gdzie to jest. Proszę.
dialogue-line-275 = -Zaraz będę.
dialogue-line-276 = -No i wszystko. Wszystkich wystrzelali, gnidy! Gnidy!!!
dialogue-line-277 = -Jednego brakuje. Kajzanowskiego tu nie ma.
dialogue-line-278 = -Myślę, że warto się rozdzielić. Ja pójdę do drugiego wyjścia z laboratorium przez ulicę, a ty przejdziesz środkiem. Spotkamy się na zewnątrz.
dialogue-line-279 = -Toż to świetnie wymyśliłeś! Ja w ogień, a ty naokoło! Idź do diabła!{" "}
dialogue-line-280 = -Nie strzelajcie! Jestem bez broni! Nie strzelajcie!
dialogue-line-281 = -A ty kto?
dialogue-line-282 = -Nie jesteś najemnikiem? Boże! Jeszcze troszkę i ci uwierzę. Nazywam się Kobold! Właściwie, a ty kto?
dialogue-line-283 = -Gdzie cała grupa?
dialogue-line-284 = - A nie ma już grupy. Wszystkich zabili! Wszystkich! Zostałem ja jeden! Niech was wszystkich diabli. Cholera!!! A ty... Ty z pierwszej kryjówki przyszedłeś? Tak? Najemnicy wszystko wiedzą. Pierwsza grupa też w niebezpieczeństwie! Muszę tam szybko dotrzeć!
dialogue-line-285 = -W takim razie idę z tobą.
dialogue-line-286 = -Po co? W jakim celu?
dialogue-line-287 = -A dlatego, że chcę wydostać się z Zony!{" "}
dialogue-line-288 = -Tak i nie powiedziałeś, jak się nazywasz. W każdym razie to już nieważne. Po prostu to... biznes, stalkerze.{" "}
dialogue-line-289 = -Dzień dobry, panie Stalkerze. Jak pan widzi, trochę umieram. Coś panu chciałem powiedzieć... Ach tak! Widzi pan, jeśli tej zarazy nie zatrzymać, po prostu nie będzie dokąd wracać. Zoną stanie się cała nasza przeklęta planeta. I cała pana prawda w tym, panie stalkerze, że pan żyje i musi żyć dalej. Prędzej czy później to wszystko się skończy, ale niech pan przyzna, że w pana przypadku lepiej późno niż wcześnie. Proszę. Niech pan weźmie tę kartę pamięci. Tu wszystkie badania, wszystkie nasze wyniki. Niech pan to przekaże, proszę, właściwym ludziom. To jedyny klucz, panie stalkerze, który może przedłużyć choćby trochę istnienie naszej miłej niebieskiej kulki. Powodzenia.
dialogue-line-290 = -I panu powodzenia.
dialogue-line-291 = -Hej, żyjesz czy nie?
dialogue-line-292 = -Co ja? Nie żyję?
dialogue-line-293 = -Chyba nie. Kiepsko, co prawda, wyglądasz. Wstać zdołasz?
dialogue-line-294 = -Wody! Nie... Jak? Dlaczego żyję? Przecież oni... strzelali do mnie?
dialogue-line-295 = -Kiepsko strzelali, znaczy. Oto woda, trzymaj. Jak się nazywasz? Imię swoje pamiętasz?
dialogue-line-296 = -Imię... Strzelec moje imię.{" "}
dialogue-line-297 = -Miło poznać, Strzelcu. Ja - Duch. Dawaj, pomogę ci wstać.
dialogue-line-298 = -Zona... rozumiesz? To, że żyję i teraz rozmawiam... Ona mnie wyciągnęła! Uratowała!
dialogue-line-299 = -Uratował cię przypadek, Strzelcu. W każdym razie pora ci do domu.
dialogue-line-300 = -Nie. Nie! Nic nie jest skończone. Wszystko się dopiero zaczyna. Duchu... to wszystko dopiero początek...
dialogue-line-301 = -Gniazdo! Gniazdo! To Orzeł siedem. Odbiór?!
dialogue-line-302 = -Orzeł, to Gniazdo! Znamy miejsce, gdzie dowódca grupy ostatni raz wychodził na łączność. Przekazujemy wam współrzędne. Natychmiast udajcie się w to miejsce i znajdźcie go! Jak zrozumiano? Odbiór!
dialogue-line-303 = -Rozkaz zrozumiałem. Bez odbioru.{" "}
dialogue-line-304 = -Gniazdo! Gniazdo! To Orzeł siedem. Odbiór?!
dialogue-line-305 = -Orzeł to gniazdo! Odbiór!
dialogue-line-306 = -Rozkaz wykonany! Odbiór!
dialogue-line-307 = -Orzeł siedem, przekazujemy wam współrzędne "punktu wyjścia". Wasza misja wykonana. Opuszczacie Zonę. Odbiór.
dialogue-line-308 = -Rozkaz zrozumiałem. Bez odbioru.
legacy-text-309 = waga
legacy-text-310 = cena
legacy-text-311 =
    Apteczka polowa.
    Pozwala leczyć nieznaczne rany.
    Przywraca 25 punktów zdrowia.
    Cena : 100.
    Waga: 0,5.
legacy-text-312 =
    Apteczka wojskowa.
    Pozwala leczyć ciężkie rany.
    Przywraca 75 punktów zdrowia.
    Cena : 250.
    Waga: 1.
legacy-text-313 =
    Kompleks antyradiacyjny.
    Zdejmuje efekt radiacji i anomalii.
    Cena: 250.
    Waga: 0,3.
legacy-text-317 =
    Magazynek AKS-74U.
    Pojemność: 30.
    Waga: 0,3.
legacy-text-318 =
    Magazynek OC-14 "Groza".
    Pojemność: 30.
    Waga: 0,4.
legacy-text-319 =
    Magazynek Enfield L85S.
    Pojemność: 25.
    Waga: 0,3.
legacy-text-320 =
    Kurtka skórzana.
    Ochrona bazowa. Używają przeważ. bandyci. Minimal. ochrona przed kulami.{" "}
    Ochrona przed kulami(%): 10.
    Ochrona przed radiacją(%): 0.
    Ochrona przed anomaliami(%): 10.
    Cena: 200.
    Waga: 3.
legacy-text-321 =
    Kurtka kolcza.
    Gęsta kurtka z grubych metal. kółek. Mała ochrona przed kulami.
    Ochrona przed kulami(%): 15.
    Ochrona przed radiacją(%): 0.
    Ochrona przed anomaliami(%): 0.
    Cena: 400.
    Waga: 4,5.
legacy-text-322 =
    Kombinezon najemnika.
    Bazowa ochrona stalkera. Ma średnią kuloodpor. i minimal. ochronę przed radiacją i anomaliami.
    Ochrona przed kulami(%): 25.
    Ochrona przed radiacją(%): 5.
    Ochrona przed anomaliami(%): 5.
    Cena: 850.
    Waga: 7.
legacy-text-323 =
    Pancerz  Sewa{" "}
    Wśród stalkerów uchodzi za najlepszy pancerz w walce ogniowej. Ma największą kuloodpor., ale przy tym średnią ochronę przed radiacją i anomaliami.
    Ochrona przed kulami(%): 45.
    Ochrona przed radiacją(%): 20.
    Ochrona przed anomaliami(%): 30.
    Cena:3000.
    Waga: 5.
legacy-text-324 =
    Kombinezon stalkera .
    Nowocz. wariant kombinezonu najemnika. Ma średnią kuloodpor. i średnią ochronę przed radiacją i anomaliami.
    Ochrona przed kulami(%): 30.
    Ochrona przed radiacją(%): 15.
    Ochrona przed anomaliami(%): 20.
    Cena: 1200.
    Waga: 11.
legacy-text-325 =
    SSP-99 "Ekolog".
    Minimal. kuloodpor. kompens. prawie 100 % ochroną przed anomaliami i radiacją.
    Ochrona przed kulami(%): 20.
    Ochrona przed radiacją(%): 80.
    Ochrona przed anomaliami(%): 90.
    Cena: 4000.
    Waga: 8.
legacy-text-326 =
    Pistolet Fort 12. Pistolet policyj. przeznacz. Ma znakomitą celność, dużą pojemność magazynka i wygodną rękojeść. Używany. przez wojska rządowe.{" "}
    Pojemność magazynka: 12.
    Celność(%): 75.
    Zadawane obrażenia: 15.
    Szybkość przeładowania(sek): 0,4.
    Waga: 1.
legacy-text-327 =
    AK/AKM zaprojektowano maksym. tanim, niezawodnym i prostym, przy czym nieco ucierpiały wygoda użytk. i celność strzelania. AK-47 - najbardziej rozpowszech. broń w Zonie.{" "}
    Kaliber (mm): 5,45.
    Pojemność magazynka: 30.
    Celność (%): 55.
    Zadawane obrażenia: 30.
    Szybkość przeładowania (sek): 0,9.
    Waga: 3,6.
legacy-text-328 =
    OC-14 "Groza".
    Karabin szturmowy z wydłużoną lufą i przednim dodatk. chwytem do trzymania. Stworzony dla specnazu MSW pod specjalne naboje 9mm. Karabin w 70 procentach ujednolicony z AKM.{" "}
    Kaliber (mm): 9.
    Pojemność magazynka: 20.
    Celność (%): 45.
    Zadawane obrażenia: 40.
    Szybkość przeładowania (sek): 0,6.
    Waga: 2,5.
legacy-text-329 =
    Enfield L85S.
    Karabin nowej generacji belgijskiej produk. z wbudowanym celownikiem optycznym.
    Kaliber (mm): 5.56.
    Pojemność magazynka: 25.
    Celność (%): 35.
    Zadawane obrażenia: 65.
    Szybkość przeładowania (sek): 1,2.
    Waga: 5.
legacy-text-330 =
    Meduza.
    Wywołuje nieznacz. efekt pola ochronnego, zmniejszającego obrażenia od broni strzeleckiej. Obniża odporność na radiację. Zainteresowanie artefaktem przejawiają organizacje naukowe.
    Kuloodpor. +5%.
    Obniża ochronę przed radiacją -10%.
    Cena: 400.
    Waga: 0,5.
legacy-text-331 =
    Ognista kula.
    Półprzezr. czerwonaw. twór o kształcie kulistym. Stalkerzy mówią, że noszenie artefaktu zmniejsza obrażenia od broni strzeleckiej.
    Kuloodpor. +10%.
    Obniża udźwig. -10 kg.
    Cena: 500.
    Waga: 0,5.
legacy-text-332 =
    Kryształ.
    Stalkerzy twierdzą, że noszenie artefaktu podnosi wytrzymałość. Ale, niestety, artefakt negatywnie wpływa na ochronę przed kulami.
    Podnosi udźwig. +15kg.{" "}
    Kuloodpor -5%.
    Cena: 750.
    Waga: 0,5.
legacy-text-333 =
    Błysk.
    Półprzezr. amorficzny twór z bijącymi od środka promykami światła. Noszenie artefaktu na pasie lekko zwiększa zdrowie, ale obniża celność.{" "}
    Podnosi maksymal. granicę zapasu zdrowia o 50.
    Obniża celność -10%.
    Cena: 450.
    Waga: 0,5.
legacy-text-334 =
    Księżycowe światło.
    Półprzezr. amorficzny twór ze świecącym rdzeniem, generujący wokół siebie małe błyskawice - iskry. Noszenie artefaktu  zwiększa celność. Ale obniża siłę i odporność na radiację.
    Podnosi celność +6%.
    Obniża udźwig. -15 kg.
    Obniża odporność na radiację -5%.
    Cena: 600.
    Waga: 0,5.
legacy-text-335 =
    Bateria.
    Żebrowany błyszczący twór. Poprawia wszystkie charakt-ki zdrowia, wytrzymałości, radiacyj. odporności. Jednak, nosząc go, trzeba unikać wszelkich anomalii, ponieważ uszkodzenia będą wzmocnione.
    Podnosi maksymal. granicę zapasu zdrowia o 20.
    Podnosi udźwig. +10 kg.
    Podnosi odporność na radiację +10%.
    Obniża ochronę przed anomaliami -60%.
    Cena: 800.
    Waga: 0,5.
legacy-text-336 =
    Wydmuszka.
    Dwa twarde dyski, sczepione razem śluzem. Lekko zmniejsza obrażenia od wszystkich grawitac. anomalii i wybuchów, absorbując fale uderzeniowe.
    Podnosi ochronę przed anomaliami +15%.
    Cena: 500.
    Waga: 0,5.
legacy-text-337 = RDZAWY
legacy-text-338 = KALOSZ
legacy-text-339 = PŁOT
legacy-text-340 = KUJON
legacy-text-341 = GWIZDEK
legacy-text-342 = TCHÓRZ
legacy-text-343 = KRET
legacy-text-344 = MORDA
legacy-text-345 = BATIA
legacy-text-346 = KAPITAN
legacy-text-347 = MANIKOWSKI
legacy-text-348 = PASTA
legacy-text-349 = BIEŁOMOR
legacy-text-350 = WĄŻ
legacy-text-351 = KAJZANOWSKI
legacy-text-352 = KOBOLD
legacy-text-353 = DUCH
legacy-text-354 = Zabić bandytów na leśnej drodze. Rdzawy.{" "}
legacy-text-355 = Znaleźć stalkera w kanałach. Rdzawy.
legacy-text-356 = Znaleźć artefakt na bazie bandytów. Kalosz.
legacy-text-357 = Znaleźć dowódcę w legowisku bandytów. Dowództwo.
legacy-text-358 = Udać się do obozu stalkerów. Tchórzliwy bandyta.
legacy-text-359 = Rozprawić się z bandytami. Morda.
legacy-text-360 = Zdobyć baterię. Batia.
legacy-text-361 = Zlikwidować naukowca Manikowskiego. Kapitan.
legacy-text-362 = Znaleźć asystenta naukowca Kajzanowskiego w kryjówce. Manikowski.
legacy-text-363 = Przybyć do "punktu wyjścia". Dowództwo.
legacy-text-364 = Rozprawić się z przyjaciółmi Biełomora. Biełomor.
legacy-text-365 = Znaleźć kompakt-dysk w kanałach. Wąż.
legacy-text-366 = Udać się do kryjówki drugiej grupy i uporać się z zaistniałą sytuacją. Kajzanowski.{" "}
legacy-text-367 = dziennik
legacy-text-368 = CIĄG DALSZY
legacy-text-369 = NASTĄPI...
legacy-text-370 = ZOSTAŁEŚ ZABITY
legacy-text-371 = dalej
legacy-text-372 = usuń
legacy-text-373 = weź
legacy-text-374 = zdejmij
legacy-text-375 = sprzedaj
legacy-text-376 = kup
legacy-text-377 = /
legacy-text-378 =
    {" "}Perymetr został z tyłu. Patrzę w dół. Migają szare blokowiska. Zardzewiałe szkielety ciężarówek. Plac zabaw, zarośnięty pokrzywą. Na zawsze przekrzywiona karuzela. Kapitan stuka palcem w zegarek. 15 minut do obiektu. Śmigłowcem szarpnęło... Na kupę zwalili się ludzie i graty...  Mignęła wyszczerzona morda pilota... Dziki, oślepiający ból w głowie{" "}
    {" "}W uszach dzwoni... Piasek, przesiąknięty krwią, chrzęści na zębach... Słońce świeci przez dym... Niedaleko spłaszczony śmigłowiec z wygiętym ogonem... Kapitana tam nie ma... Pozostali... Na pozostałych nie zacząłem patrzeć. Nie było tam na co patrzeć.
legacy-text-379 = (C) Deweloper:
legacy-text-380 = Qplaze
legacy-text-381 = www.qplaze.com
legacy-text-382 = (C) Wydawca:
legacy-text-383 = Nomoc
legacy-text-384 = www.nomoc.com
legacy-text-385 = Miejsce katastrofy.
legacy-text-386 = Obóz.
legacy-text-387 = RADIO
legacy-text-388 = radio
legacy-text-389 = broń
legacy-text-390 = przejdź
legacy-text-391 = dodaj
legacy-text-392 = S.T.A.L.K.E.R.
legacy-text-393 = Wersja 1.1.0
dialogue-line-394 = -Pardon, chyba jestem głupi.
