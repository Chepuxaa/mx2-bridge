// Each entry has a hardware label, a standard action and (optionally) a SHIFT action.
// Highlight targets refer to the index in rows, independent of language.
const zones = [
  { title: ['Jogs & playback', 'Джоги и транспорт'], rows: [
    ['TT / JOG', ['In TT, scratch on top and nudge the rim. In JOG, use the whole wheel to bend pitch.', 'В режиме TT верхняя поверхность отвечает за скретч, обод — за подгонку. В режиме JOG для подгонки работает весь диск.'], ['Turn the jog to seek through the track on that deck.', 'Крути джог для перемотки на своей деке.']],
    ['PLAY / CUE', ['Play or pause. Use CUE to return to the main cue point.', 'PLAY запускает трек и ставит на паузу. CUE возвращает к основной метке.']],
    ['REV', ['Hold to play backwards. Release to rejoin the original timeline.', 'Удерживай для реверса. Отпусти, чтобы вернуться на исходную временную линию.']],
    ['FLX', ['Toggle Slip. The timeline keeps moving under a scratch or a Hot Cue.', 'Включи Slip. Во время скретча или удержания Hot Cue трек продолжит идти в фоне.']]
  ]},
  { title: ['Pads', 'Пэды'], rows: [
    ['HOTCUES', ['Select cues 1–8. Press an empty pad to set a cue or a lit one to jump to it.', 'Выбери метки 1–8. Пустой пэд создаёт метку, подсвеченный переходит к ней.'], ['Press HOTCUES to switch between 1–8 and 9–16. Release SHIFT before playing. SHIFT + a lit pad deletes the cue.', 'Нажми HOTCUES для смены банков 1–8 и 9–16. Отпусти SHIFT перед игрой. SHIFT + подсвеченный пэд удаляет метку.']],
    ['STEMS', ['Mute on top, solo below. Left to right — drums, bass, harmonic and vocals.', 'Сверху Mute, снизу Solo. Слева направо — ударные, бас, гармония и вокал.']],
    ['PATTERN', ['Trigger sampler slots 1–8 on deck A and 9–16 on B.', 'Запускай сэмплы 1–8 на деке A и 9–16 на деке B.'], ['Toggle the Sampler panel without switching layers. Lower Volume there if samples play too loud.', 'Открой панель Sampler без смены слоя. Если сэмплы слишком громкие, убавь там Volume.']],
    ['FLUX LOOP', ['Hold a pad for a roll. Top row runs from 1/32 to 1/4 beat, bottom from 1/2 to 4 beats.', 'Держи пэд для ролла. Сверху длины от 1/32 до 1/4 бита, снизу от 1/2 до 4 бит.'], ['No SHIFT action. Release SHIFT to select the roll layer.', 'Комбинация свободна. Отпусти SHIFT, чтобы включить роллы.']]
  ]},
  { title: ['Loop & Move', 'Loop и Move'], rows: [
    ['MOVE', ['Turn to jump by the selected interval. Press to switch between one beat and the previous step.', 'Крути для скачка на выбранный интервал. Нажатие переключает между одним битом и прежним шагом.'], ['Turn to change the Beat Jump interval without jumping. Press to set one beat.', 'Крути для изменения шага Beat Jump без скачка. Нажатие задаёт один бит.']],
    ['LOOP / SIZE', ['Turn to set loop length. Press to switch the loop on or off.', 'Поворот меняет длину петли, нажатие включает или выключает её.']],
    ['KEY LOCK', ['Tap to lock the key. With lock on, hold KEY LOCK and turn MOVE or LOOP to transpose. Press either encoder to reset while holding KEY LOCK.', 'Нажми для фиксации тональности. При включённом замке удерживай KEY LOCK и крути MOVE или LOOP по полутонам. Нажми энкодер с зажатым KEY LOCK для сброса.']]
  ]},
  { title: ['Library', 'Библиотека'], rows: [
    ['BROWSE', ['Turn to scroll. Press to focus tracks or load a stopped deck. Enable load protection in djay.', 'Крути для прокрутки. Нажми для возврата к трекам или загрузки на остановленную деку. Включи защиту загрузки в djay.'], ['Turn to browse playlists. Press to search for a track, then type on your keyboard.', 'Крути для выбора плейлиста. Нажми для поиска трека, затем введи название с клавиатуры.']],
    ['FAV / PREP ★', ['Search playlists or add and remove the selected track from the queue.', 'FAV открывает поиск плейлистов. Звезда добавляет трек в очередь или убирает его.'], ['FAV goes back. PREP opens the queue.', 'FAV возвращает назад. PREP открывает очередь.']],
    ['PREVIEW', ['Tap to preview. Hold and turn BROWSE to seek in the preview.', 'Нажми для предпрослушки. Удерживай и крути BROWSE для перемотки.']],
    ['VIEW', ['Show or hide the library.', 'Показать или скрыть библиотеку.'], ['Focus the track list.', 'Вернуться к списку треков.']]
  ]},
  { title: ['Deck FX', 'FX дек'], rows: [
    ['1 · FX KILL', ['Press to silence active slots. Press again to restore them. The knob sets Dry/Wet for all three.', 'Нажми, чтобы выключить активные слоты. Повторное нажатие вернёт их. Ручка задаёт Dry/Wet для всех трёх.'], ['Disable active slots and clear the saved selection.', 'Выключи активные слоты и очисти запомненный набор.']],
    ['2 / 3 / 4', ['Toggle slots 1, 2 and 3. Turn the knobs above to adjust their parameters.', 'Включай слоты 1, 2 и 3. Ручки над кнопками меняют их параметры.'], ['Press to choose the next effect in that slot.', 'Нажми для выбора следующего эффекта в этом слоте.']],
    ['← / →', ['Channel arrows assign the left or right FX unit to this deck. Existing effects stay on their original decks.', 'Стрелки канала назначают ему левый или правый блок FX. Уже включённые эффекты остаются на своих деках.']]
  ]},
  { title: ['Mixer', 'Микшер'], rows: [
    ['VOLUME / CROSS', ['The two vertical faders control deck levels. The crossfader blends A and B.', 'Вертикальные фейдеры задают громкость дек. Кроссфейдер меняет баланс между A и B.']],
    ['GAIN / HI / MID / LOW', ['Set input gain and three EQ bands. The EQ stays mapped when you switch to STEMS.', 'Входное усиление и три полосы эквалайзера работают и при включённых STEMS.']],
    ['MAIN / CLIP', ['Set master level. Red lights up for 300 ms after either master MIDI meter reaches 127.', 'MAIN задаёт громкость мастера. Красная лампа горит 300 мс после пика MIDI 127 на любом канале мастера.']],
    ['MIX / VOL', ['Blend cue and master, then set headphone level. Use the headphone buttons to monitor a channel.', 'MIX смешивает CUE и мастер, VOL задаёт громкость наушников. Кнопки наушников включают прослушку канала.']],
    ['LEVEL A / B', ['Nine LEDs per deck show the pre-fader level via OSC, from −48 to 0 dB. The CLIP lamp uses the master MIDI meters.', 'Каждая шкала показывает уровень до фейдера по OSC. Девять сегментов от −48 до 0 дБ. CLIP отдельно получает пики мастера по MIDI.']],
    ['MIC', ['Toggle the microphone input selected in djay. Start with the rear MIC VOL turned down.', 'Включи выбранный в djay микрофон. Сначала убавь MIC VOL на задней панели.']]
  ]},
  { title: ['Mixer FX', 'Mixer FX'], rows: [
    ['1 / 2 / 3 / 4', ['Reverb FX, Gate FX, Alarm and Reverb. Tap to select an effect for both decks.', 'Reverb FX, Gate FX, Alarm и Reverb. Короткое нажатие выбирает эффект для обеих дек.']],
    ['FILTER', ['Select the standard filter. Turn the corresponding knob to adjust it.', 'Выбери обычный фильтр и крути ручку нужной деки.']],
    ['FX', ['Tap to toggle the FX Filter. To assign one side, hold a selector and press FX on that channel.', 'Нажми для переключения FX Filter. Для назначения одной деке удерживай селектор и нажми FX на её канале.']]
  ]},
  { title: ['Tempo & sync', 'Темп и синхронизация'], rows: [
    ['TEMPO', ['Move through the on-screen position to pick up tempo. Centre is 0%.', 'Для подхвата проведи фейдер через текущее положение на экране. Центр соответствует 0%.']],
    ['SNC / MST', ['Tap SNC to sync. Tap MST to choose the leader. Its button brightens when djay confirms.', 'Нажми SNC для синхронизации, MST для выбора ведущей деки. При подтверждении от djay кнопка станет ярче.']],
    ['MST + SNC', ['Press both in either order to reset tempo to 0%. Release both before the next gesture.', 'Нажми обе кнопки в любом порядке для сброса темпа к 0%. Перед следующим действием отпусти обе.']]
  ]}
];
