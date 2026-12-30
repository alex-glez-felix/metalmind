# Presupuesto de rendimiento

> Decisión del 2026-10-18. Enlazado desde [03 §8](research/03-core-architecture.md#8-hitos-del-mvp). El rendimiento es la prioridad número uno de Metalmind: este documento dice cuánto puede tardar cada operación, cómo se mide y qué impide que empeore sin que nadie se entere.

## De dónde salen los números

- **Un frame**: 16.7 ms a 60 Hz y 4.17 ms a 240 Hz. El spike sostuvo 240 fps con 0.7 ms de CPU por frame ([04](research/04-spike-gpui.md)), así que el render no es lo que limita: lo que pase en el núcleo por cada tecla es lo que puede hacer perder frames.
- **Lo que corre en cada tecla** (escribir, borrar, mover, un comando de Normal) tiene **1 ms** de núcleo. Así queda casi todo el frame para layout y paint, también a 240 Hz y en una máquina más lenta que la de desarrollo.
- **Lo que va a correr mientras se escribe en un prompt** (el finder en `space f`, la búsqueda con `/` si se hace incremental como el `incsearch` de nvim) tiene **8 ms**: la mitad de un frame de 60 Hz, la otra mitad es de la UI. Si no cabe, pasa a un hilo de fondo, que es más complejo; el presupuesto dice cuándo hace falta.
- **Un comando que se lanza una vez** y toca todo el buffer (`:%s`, el undo de un `:%s`, una macro con count) tiene **16 ms** en una nota de 5 k líneas: termina antes del frame siguiente y no se ve ningún salto.
- **Una búsqueda en todo el vault** corre en hilos de fondo y entrega en streaming: **100 ms** con 5 k notas, que se siente inmediato, y **1 s** con 50 k. Lo que sí bloquea la UI es cancelar la anterior al escribir otra letra, y eso tiene los 8 ms de un prompt. Buscar en una nota abierta con cambios sin guardar es en memoria y en el mismo hilo: también 8 ms.
- **Lo que pasa en segundo plano** (indexar el vault) no bloquea la UI, pero el finder y el árbol lo esperan: abrir 5 k notas tiene que estar antes de que la ventana pinte su primer frame (~300 ms). Registrar la versión de una nota en el historial también va en segundo plano: el guardado no la espera, porque comprimir la primera versión de una nota de 50 k líneas pasa de 160 ms.
- **Tamaños**: 5 k líneas es una nota larga; 50 k, el peor caso realista (un log, una nota exportada). 5 k notas es un vault grande de Obsidian; 50 k, uno enorme.

Los objetivos valen para la **máquina de pruebas** de los hitos (la de 04, con GPU). Los números de hoy salen de una máquina de escritorio x86_64 más rápida, así que lo que quede a menos del doble de su objetivo se marca ⚠️: en la máquina de pruebas puede no cumplir.

## Presupuesto y números de hoy

Medido el 2026-10-18 con `divan` en release, mediana de cada benchmark, en una máquina de escritorio x86_64 con Linux. Las notas salen de `metalmind_perf::note` y los vaults de `metalmind_perf::vault_paths` (las rutas) y `metalmind_perf::write_vault` (en disco, notas de ~1.5 KB): texto sintético y determinista, nada de datos reales. La búsqueda de texto se mide con la caché de disco caliente; en frío y el umbral de `tantivy`, en [03 §4](research/03-core-architecture.md). Lo que escribe en disco (guardar, el historial) se midió en un sistema de archivos en disco y no en tmpfs, donde `fsync` no cuesta nada.

| Operación | Objetivo | Hoy | | Bench |
|---|---|---|---|---|
| Arranque al primer frame, archivo chico / 50 k líneas / en un vault de 5 k notas (abre el vault antes de la ventana) | ≤ 300 ms | p50 109–166 / 162–233 / 187–192 ms (lavapipe); 244–297 ms el spike en la máquina de pruebas | ⚠️ | `metalmind` `ui` ([abajo](#benchmark-de-la-ui)) |
| `metalmind add` / `metalmind search` de punta a punta (proceso entero, vault de 500 notas, build de debug) | ≤ 500 ms | 4 / 6 ms | ✅ | medido a mano; en CI solo que no arrancan la GUI (test `add_y_search_terminan_en_un_vault_de_500_notas`, sin display). Leer el vault lee el disco con varios hilos y no se cuenta en instrucciones; sus índices, sí (`metalmind-vault` `instrucciones` y sus pruebas de complejidad) |
| Primer `space f` en un vault de 5 k notas, hasta abrir la nota elegida | ≤ 300 ms (el vault, antes del primer frame) | p50 31–41 ms, p95 ≤ 42 ms (lavapipe) | ✅ | `metalmind` `ui` |
| Tecla en Insert / Normal / `ctrl-d`, 50 k líneas, de la tecla al frame | < 16 ms | p50 0.95–1.02 / 0.86–0.89 / 1.49–1.57 ms; p95 ≤ 1.8 ms (lavapipe) | ✅ | `metalmind` `ui` |
| Render: CPU por frame (`render` de la raíz → último `paint`), mismas teclas y ráfaga de `ctrl-d` | ≤ 4 ms (240 Hz) | p50 0.72–1.42 ms, p95 ≤ 1.7 ms (lavapipe); p99 1.05 ms el spike | ✅ | `metalmind` `ui` |
| Ráfaga de 200 `ctrl-d` sin esperar cada frame, 50 k líneas | un frame por tecla | 200 frames, 1.15–1.19 ms por tecla (lavapipe) | ✅ | `metalmind` `ui` |
| Tecla en Insert, núcleo, 5 k / 50 k líneas | ≤ 1 ms | 1.7 / 3.8 µs | ✅ | `metalmind-vim` `tecla_en_insert` |
| Backspace en Insert, 5 k / 50 k | ≤ 1 ms | 1.1 / 2.6 µs | ✅ | `metalmind-vim` `backspace_en_insert` |
| `dd` / `ciw` / `.` / `u` en 5 k | ≤ 1 ms | 3.1 / 12.7 / 6.2 / 2.9 µs | ✅ | `metalmind-vim` |
| `]]` con el estilo ya calculado (en el editor), 5 k / 50 k | ≤ 1 ms | 6.6 / 98 µs | ✅ | `metalmind-vim` `siguiente_heading` |
| `Enter` al final de un ítem de lista (lo continúa), 5 k / 50 k | ≤ 1 ms | 33 / 184 µs | ✅ | `metalmind-vim` `enter_en_un_item` |
| `]]` en un motor sin editor (calcula el estilo de cero), 5 k / 50 k | ≤ 16 / 160 ms | 5.4 / 58 ms | ✅ | `metalmind-vim` `siguiente_heading_sin_estilo` |
| Macro de 7 teclas, `100@a`, en 5 k | ≤ 16 ms | 1.8 ms | ✅ | `metalmind-vim` `macro_100_veces` |
| `:%s/nota/apunte/g` en 5 k (cada `nota` del texto) | ≤ 16 ms | 6.6 ms | ✅ | `metalmind-vim` `sustituir_todo` |
| `u` de ese `:%s` | ≤ 16 ms | 2.9 ms | ✅ | `metalmind-vim` `deshacer_sustituir_todo` |
| `:%s` en 50 k | ≤ 160 ms | 84 ms | ⚠️ | `metalmind-vim` `sustituir_todo` |
| `:sort` en 5 k / 50 k | ≤ 16 / 160 ms | 0.71 / 11 ms | ✅ | `metalmind-vim` `ordenar` |
| `:g/nota/d` en 5 k / 50 k; su `u` en 5 k ([en otra máquina](#g-y-normal)) | ≤ 16 / 160 ms; ≤ 16 ms | 10.9 / 114 ms; 2.0 ms | ⚠️ | `metalmind-vim` `global_borrar`, `deshacer_global_borrar` |
| `:g/nota/s/nota/apunte/` en 5 k / 50 k ([ídem](#g-y-normal)) | ≤ 16 / 160 ms | 13.1 / 151 ms | ⚠️ | `metalmind-vim` `global_sustituir` |
| `:g/^/m0` y `:%norm Ax` en 5 k ([ídem](#g-y-normal)) | ≤ 16 ms | 15.2 / 11.6 ms | ⚠️ | `metalmind-vim` `global_mover_arriba`, `normal_en_cada_linea` |
| `:g/^/m0` y `:%norm Ax` en 50 k ([ídem](#g-y-normal)) | ≤ 160 ms | 163 / 132 ms | ⚠️ | ídem |
| `/` sin coincidencias en 50 k (recorre todo) | ≤ 8 ms | 0.34 ms | ✅ | `metalmind-vim` `buscar_sin_resultado` |
| `?`, `/\<…\>` y `:%s` sin coincidencias en 50 k | ≤ 8 ms | 0.35 / 0.37 / 0.35 ms | ✅ | `metalmind-vim` `…_sin_resultado` |
| `/` hasta la siguiente coincidencia en 50 k; `n` | ≤ 1 ms | 36 µs; 2 µs | ✅ | `metalmind-vim` |
| Scan de `metalmind-syntax`, nota de 5 k | ≤ 8 ms | 1.3 ms | ✅ | `metalmind-syntax` `nota` |
| Scan, nota de 50 k | ≤ 50 ms | 11.7 ms | ✅ | `metalmind-syntax` `nota` |
| Scan patológico: línea de 1 MB / 5 k rachas de `#` / 5 k `[[` sin cerrar / 5 k títulos `(` sin cerrar / rachas de 1 a 2 000 backticks | ≤ 16 ms y lineal | 3.2 / 0.5 / 0.2 / 0.3 / 1.4 ms | ✅ | `metalmind-syntax` |
| Scan de una nota con 200 fórmulas / una línea con 5 k `$` sin cerrar (precios) | ≤ 8 ms y lineal | 25 / 65 µs | ✅ | `metalmind-syntax` `nota_con_200_formulas`, `dolares_sin_cerrar` |
| Estilo de las líneas de una nota con 200 fórmulas, de cero | ≤ 16 ms | 0.17 ms | ✅ | `metalmind-syntax` `estilo_de_200_formulas` |
| Estilo de las líneas tras una tecla en un párrafo (repintar el tramo y la ventana), nota de 5 k / 50 k | ≤ 1 ms | 8.8 / 38 µs | ✅ | `metalmind-syntax` `tecla_en_un_parrafo` |
| Estilo tras abrir una cerca sin cierre arriba (todo lo de abajo pasa a ser código; se pinta la ventana), 5 k / 50 k | ≤ 1 ms | 22 / 375 µs | ✅ | `metalmind-syntax` `abrir_una_cerca_arriba` |
| Estilo de todas las líneas de cero (abrir e ir al final), 5 k / 50 k | ≤ 16 / 160 ms | 3.9 / 39 ms | ✅ | `metalmind-syntax` `estilo_de_cero` |
| Estilo tras una tecla en un párrafo de 5 k líneas sin ninguna en blanco (repinta el párrafo) | ≤ 16 ms y lineal | 5.9 ms | ✅ | `metalmind-syntax` `tecla_en_un_parrafo_de_5k` |
| Decidir qué se ve de cada línea (`DisplayLine::composed`) en una ventana de 60 líneas densas en marcado, 2026-12-24 (servidor virtual de 2 hilos, no comparable con lo de arriba; hoy solo se componen las fórmulas y esa nota no tiene: es la base del live preview, [10](research/10-live-preview.md) §6) | ≤ 100 µs | 1.1 µs | ✅ | `metalmind-syntax` `componer_una_ventana_densa` |
| Layout de las 200 fórmulas de esa nota en el hilo de la UI: caché fría (cada una nueva) / caliente | ≤ 16 ms / ≤ 1 ms | 6.6 ms / 6 µs | ✅ | `metalmind-ui` `medir_200_en_frio`, `medir_200_en_caliente` |
| Pintar las 22 fórmulas del spike, escala 1 / 2 (en el fondo) | segundo plano | 2.6 / 5.5 ms (0.12 / 0.25 ms cada una) | ✅ | `metalmind-ui` `pintar_las_22` |
| Nota con 200 fórmulas: primer frame / hasta pintar las visibles (cachés frías) | ≤ 300 ms | p50 111 / 134 ms (lavapipe) | ✅ | `metalmind` `ui` |
| Nota con 200 fórmulas: `ctrl-d` con caché fría / caliente, tecla en Insert junto a fórmulas / dentro de un bloque, de la tecla al frame | < 16 ms | p50 0.94 / 0.73 / 0.82 / 0.73 ms; p95 ≤ 1.6 ms (lavapipe) | ✅ | `metalmind` `ui` |
| Pizarra de 2 000 elementos: leerla / construir la escena / decidir qué se pinta | ≤ 16 ms al abrir; ≤ 1 ms por frame | 0.7 / 11.7 ms / 2.7–11 µs | ⚠️ | `metalmind-ui` `board` |
| Pizarra de 2 000 elementos, pan al 100 % y de lejos: intervalo p99 (GPU, 60 Hz) y CPU por frame | a tiempo; ≤ 4 ms | 18.6 / 17.9 ms; p50 0.75 / 0.49 ms | ✅ | a mano, [09](research/09-pizarra.md) "Estado" |
| Pizarra de 2 000 elementos: un frame de arrastre (reconstruir una caja con sus flechas) / soltar / una edición (leer, escribir y sacar las líneas) | ≤ 1 ms por frame; ≤ 4 ms al editar | 66 / 90 µs / 1.3 ms | ✅ | `metalmind-ui` `board` |
| Pizarra de 2 000 elementos, arrastrar una caja al 100 % y de lejos, `h l` sobre lo elegido, zoom continuo: intervalo p99 (GPU, 60 Hz) y CPU por frame | a tiempo; ≤ 4 ms | 33.5 / 17.7 / 19.1 / 34.0 ms; p50 1.20 / 3.26 / 2.01 / 3.32 ms | ✅ | a mano, [09](research/09-pizarra.md) |
| Abrir el vault, 5 k notas (walk, watcher, índices de links y de tags) | ≤ 200 ms | 28.5 ms | ✅ | `metalmind-vault` `abrir_5k_notas` |
| Abrir el vault, 50 k notas | ≤ 2 s | 329 ms | ✅ | `metalmind-vault` `abrir_50k_notas` |
| Abrir con la caché al día, 5 k / 50 k notas (servidor virtual de 2 hilos, no comparable con lo de arriba: ver "Caché de las notas") | ≤ 200 ms / ≤ 2 s | 168 ms / 1.55 s | ✅ | `metalmind-vault` `abrir_5k_notas_con_cache`, `abrir_50k_notas_con_cache` |
| Índice de links de cero, 5 k / 50 k notas (30 k / 300 k links): nombres repetidos en las 100 carpetas; únicos | ≤ 200 ms / ≤ 2 s | 16 / 235 ms; 18 / 275 ms | ✅ | `metalmind-vault` `indexar_links`, `indexar_links_nombres_unicos` |
| Índice de links, un cambio del watcher: modificar una nota / crear una cuyo nombre usan 300 links | ≤ 16 ms | 7.7 µs / 0.30 ms | ✅ | `metalmind-vault` `modificar_una_nota`, `crear_una_nota_que_empata` |
| Publicar el índice de links en cada lote (clonarlo), 5 k / 50 k | ≤ 16 / 160 ms | 8 / 11 ns (antes de [#60](https://github.com/alex-glez-felix/metalmind/issues/60), 5.7 / 88 ms) | ✅ | `metalmind-vault` `clonar_el_indice` |
| Publicar el índice de archivos en cada lote (clonarlo), 5 k / 50 k | ≤ 16 / 160 ms | 4 / 4 ns (antes de [#60](https://github.com/alex-glez-felix/metalmind/issues/60), 0.23 / 4.8 ms) | ✅ | `metalmind-vault` `clonar_el_indice_de_archivos` |
| Un lote con una nota editada, solo los índices de links y de archivos (sin el refresh del watcher, el disco ni los tags): ponerse al día y publicarlos, 5 k / 50 k ([#60](https://github.com/alex-glez-felix/metalmind/issues/60)) | no depende del vault | 10 / 16 µs (antes, 7.2 / 104 ms); escanear esa nota, 0.5 µs | ✅ | `metalmind-vault` `publicar_una_nota_cambiada`, `reescanear_una_nota`; test `publicar_una_nota_cambiada_no_depende_del_vault` |
| Un nombre en cada carpeta (`index.md` en 8 000 carpetas): armar el índice / crear otra | lineal | 60 / 6.8 ms | ✅ | test `un_nombre_en_cada_carpeta_es_lineal` |
| `gd` en una nota de 5 k líneas (escanea el buffer) | ≤ 16 ms | 0.93 ms | ✅ | `metalmind-vault` `seguir_un_link_en_5k_lineas` |
| Autocompletado de `[[`: el destino de una página de 50 notas | ≤ 8 ms | 0.10 ms | ✅ | `metalmind-vault` `nombrar_50_notas_para_completar` |
| Pegar una imagen de 200 KB (escribirla, `fsync`, comprobar que el vault la ve y armar su embed), vault de 5 k / 50 k notas, en SSD | ≤ 16 ms | 2.8 / 3.1 ms (el `fsync` llega a ~100 ms: va en el fondo, como guardar) | ✅ | `metalmind-vault` `pegar_una_imagen` |
| Plan de renombre: una nota / mover una carpeta de 500 notas | ≤ 16 ms | 8.3 µs / 9.3 ms | ✅ | `metalmind-vault` `plan_de_renombrar_una_nota`, `plan_de_mover_una_carpeta` |
| Mover esa carpeta con cada nombre en las 100 carpetas (peor caso) | lineal | 24 ms | ✅ | test `planear_mover_una_carpeta_es_lineal` |
| Abrir el vault, 5 k notas y 100 pizarras de 200 elementos, que también se indexan ([09](research/09-pizarra.md) §5): leyéndolas / con la caché al día | ≤ 200 ms | 33.6 / 28.4 ms (sin pizarras, 29.9 / 28.4 ms) | ✅ | `metalmind-vault` `abrir_5k_notas_y_100_pizarras`, `abrir_5k_notas_y_100_pizarras_con_cache` |
| Abrir con tags: 5 k notas y 200 páginas de tag / 50 k y 2 000 | ≤ 200 ms / ≤ 2 s | 32 / 345 ms | ✅ | `metalmind-vault` `abrir_con_tags` |
| Consulta de tags `#t1 -#t3`, un tag cuyos descendientes cubren el 99 % de las notas, 5 k / 50 k | ≤ 16 ms | 0.67 / 13 ms | ⚠️ | `metalmind-vault` `consulta_por_tag_con_descendientes` |
| Panel de tags entero (conteos y orden), 5 k / 50 k | ≤ 16 / 160 ms | 1.15 / 28 ms | ✅ | `metalmind-vault` `panel_de_tags` |
| Panel de tags en focus (`area-1/ #t1`), 5 k / 50 k | ≤ 16 / 160 ms | 1.35 / 30 ms | ✅ | `metalmind-vault` `panel_en_focus` |
| Candidatos del autocompletado de `#`, 5 k / 50 k | ≤ 16 / 160 ms | 0.90 / 25 ms | ✅ | `metalmind-vault` `candidatos_de_autocompletado` |
| Plan de renombrar un tag con página, hijos y alias, 5 k / 50 k | ≤ 16 / 160 ms | 0.05 / 1.0 ms | ✅ | `metalmind-vault` `plan_de_renombrar_un_tag_con_pagina` |
| Publicar los tags en cada lote (clonarlos), 5 k / 50 k | ≤ 16 / 160 ms | 14 / 14 ns (antes de [#60](https://github.com/alex-glez-felix/metalmind/issues/60), 1.7 / 33 ms) | ✅ | `metalmind-vault` `clonar_los_tags` |
| Publicar los tags tras cambiar una nota, 5 k / 50 k ([#60](https://github.com/alex-glez-felix/metalmind/issues/60)) | lo que reescanearla | 13 / 13 µs; reescanearla, 3–4 µs | ✅ | `metalmind-vault` `publicar_una_nota_cambiada`, `reescanear_una_nota` |
| Árbol del panel, todo abierto: armarlo, 5 k / 50 k notas | ≤ 16 ms | 0.11 / 1.3 ms | ✅ | `metalmind-ui` `construir_todo_abierto` |
| Lista de notas, 5 k notas y 200 páginas de tag: armarla en su orden (todas / el buzón / un tag con descendientes) en el hilo de la UI | ≤ 16 ms | 1.7 / 2.5 / 3.2 ms (máquina cargada con otros builds) | ✅ | `metalmind-ui` `armar_la_lista_de_5k` |
| Lista de notas, 5 k: una tecla en su filtro (`n` / `#t1 -#t3 nota` / `zzz`) | ≤ 8 ms | 0.16 / 0.27 / 0.07 ms | ✅ | `metalmind-ui` `tecla_en_el_filtro_de_5k` |
| Lista de notas, 5 k: mirar la fecha de cada nota, sin abrirla (en el fondo, al abrir la ventana) | segundo plano, antes de que la lista se vea | 0.7 ms (leer título y extracto además de la fecha costaba 9.5 ms) | ✅ | `metalmind-ui` `mirar_las_fechas_de_5k` |
| Árbol: abrir o cerrar una carpeta, 5 k / 50 k | ≤ 1 ms | 0.13 / 1.6 ms | ❌ | `metalmind-ui` `expandir_y_colapsar` ([#59](https://github.com/alex-glez-felix/metalmind/issues/59)) |
| Árbol: bajar una fila | ≤ 1 ms | 20 ns | ✅ | `metalmind-ui` `bajar_una_fila` |
| Árbol: filtrar con `/`, peor consulta (`tema nota`), 5 k / 50 k | ≤ 8 ms | 2.6 / 35 ms | ❌ | `metalmind-ui` `filtrar` ([#59](https://github.com/alex-glez-felix/metalmind/issues/59)) |
| Árbol: aplicar el rename de las 10 carpetas de arriba que manda el watcher, 5 k / 50 k | ≤ 16 ms | 0.19 / 1.8 ms | ✅ | `metalmind-ui` `aplicar_un_rename` |
| Guardar una nota, 5 k / 50 k líneas (`Vault::save`: escritura atómica con `fsync`, lo que espera la UI) | ≤ 16 ms | 3.0 / 4.8 ms | ✅ | `metalmind-vault` `guardar_desde_el_vault` |
| Historial: versión con una línea cambiada, 5 k / 50 k (en el hilo del vault) | segundo plano y lineal | 1.5 / 5.1 ms | ✅ | `metalmind-vault` `version_con_una_linea_cambiada`, test `una_version_con_una_linea_cambiada_es_lineal` |
| Historial: primera versión / todas las líneas cambiadas, 5 k / 50 k (en el hilo del vault) | segundo plano | 18 / 171 ms; 33 / 342 ms | ✅ | `metalmind-vault` `primera_version`, `version_con_todo_cambiado` |
| Finder, 5 k rutas, peor consulta (`tema nota`): ordenar todo y las posiciones de 50 | ≤ 8 ms | 0.67 ms | ✅ | `metalmind-search` |
| Finder, 50 k rutas, peor consulta | ≤ 8 ms | 6.8 ms (en el fondo: no bloquea la UI) | ⚠️ | `metalmind-search` |
| Finder, una tecla en el picker con 5 k rutas: filtrar todo y preparar las 12 filas visibles, peor consulta (`tema nota`) | ≤ 8 ms | 0.75 ms | ✅ | `metalmind-ui` `picker` |
| Texto completo en el vault, palabra en 1 de cada 1 000 notas (lee todo), 5 k / 50 k notas | ≤ 100 ms / ≤ 1 s | 6.0 / 33 ms | ✅ | `metalmind-search` `palabra_rara` |
| Texto completo, palabra en casi todas las notas, 5 k / 50 k | ≤ 100 ms / ≤ 1 s | 11 / 116 ms | ✅ | `metalmind-search` `palabra_comun` |
| Texto completo, regex sin literal que la acelere, 5 k / 50 k | ≤ 100 ms / ≤ 1 s | 12 / 49 ms | ✅ | `metalmind-search` `regex_de_fecha` |
| Empezar una búsqueda de texto, recibir la primera nota y cancelarla, 5 k / 50 k | ≤ 8 ms | 1.3 / 1.4 ms | ✅ | `metalmind-search` `empezar_y_cancelar` |
| Texto completo en una nota abierta de 5 k líneas: palabra frecuente / sin resultado | ≤ 8 ms | 0.95 ms / 18 µs | ✅ | `metalmind-search` `nota_en_memoria` |
| `space /`, una tecla en el hilo de la UI con la búsqueda anterior corriendo (validar el patrón y mandarlo al hilo), 5 k / 50 k notas | ≤ 8 ms | 38 / 36 µs | ✅ | `metalmind-ui` `tecla_con_una_busqueda_corriendo` |
| `space /`, de la tecla al primer resultado (cancelar la anterior, buscar en una nota abierta de 5 k líneas y lanzar la nueva, en el hilo de la búsqueda), 5 k / 50 k | ≤ 100 ms | 2.5 / 2.4 ms | ✅ | `metalmind-ui` `de_la_tecla_al_primer_resultado` |
| `space /`, recibir un lote de 50 notas y preparar las 12 filas visibles | ≤ 8 ms | 31 µs | ✅ | `metalmind-ui` `recibir_un_lote_y_preparar_las_filas` |
| Buffer: insertar / borrar un carácter en 50 k | ≤ 0.1 ms | 5.2 / 2.8 µs | ✅ | `metalmind-buffer` |
| Buffer: undo + redo de una edición en 50 k | ≤ 0.1 ms | 2.0 µs | ✅ | `metalmind-buffer` |
| Buffer: una edición por línea en un lote, 5 k / 50 k | ≤ 16 / 160 ms | 4.4 / 60 ms | ✅ | `metalmind-buffer` `una_edicion_por_linea` |
| Buffer: undo de ese lote, 5 k / 50 k | ≤ 16 / 160 ms | 2.5 / 34 ms | ✅ | `metalmind-buffer` |
| Ordenar un lote del watcher con muchos renames | lineal | lineal: 1.4 / 7.8 / 35 ms con 1 k / 5 k / 20 k | ✅ | test `ordenar_muchos_renames_es_lineal` |

Los tags (05 §9), medidos el 2026-10-18 en la misma máquina: el vault de `metalmind_perf::tagged_vault`, con las rutas de `vault_paths`, una nota de cada diez sin tags y las demás con un tag en `tags:`, dos en el texto y un alias, y una página de tag cada 25 notas en un árbol de `parents` con varios padres. Abrir el vault también escanea los tags de cada nota: en la misma máquina, `main` con solo el índice de links abría 5 k y 50 k notas en 33.9 y 434 ms, y los tags suman 4.8 y 45 ms (un 14 % y un 10 %). El objetivo de la consulta es el de 05 §9 (filtrar `space f` por un tag con descendientes); con 50 k notas, 8 de sus 13 ms son juntar en un conjunto las rutas de 2 800 tags, lo que bajaría con ids de nota (el `NoteId` de M3). La UI no la repite mientras solo cambia la parte difusa de la consulta. El panel y los candidatos se arman una vez por `VaultUpdate`, no por tecla.

El estilo de las líneas del editor (03 §2, "Estilo en el editor"), medido el 2026-10-18 en la misma máquina: tras cada tecla se repinta el tramo editado (hasta la línea en blanco o la cerca que lo cierran) y lo que falta de la ventana, y lo de abajo se reusa en cuanto el estado coincide. Pintar de cero solo pasa la primera vez que se va al final de una nota larga: al abrirla se pinta la ventana. Abrir una cerca que no cierra cambia el estado de todo lo de abajo, pero se pinta solo la ventana; lo que cuesta con 50 k líneas es correr un lugar las 50 k entradas del estilo. La tecla del motor en Insert subió un 2 % en instrucciones (22.3 k a 22.8 k con 5 k líneas): mover la ventana ahora mide lo que mide cada línea.

Las filas de la UI se miden con lavapipe (abajo), que no es la máquina de pruebas: el arranque queda en ⚠️ hasta medir la app ahí. Bajo lavapipe entra en el objetivo, pero no se puede trasladar: con GPU, el spike midió 244–297 ms, más que lo que da lavapipe en una máquina de escritorio.


## Caché de las notas

Abrir el vault con y sin la [caché en disco](research/03-core-architecture.md) ([#241](https://github.com/alex-glez-felix/metalmind/issues/241)), en un servidor virtual x86_64 de 2 hilos y disco virtual, con otros procesos corriendo: sirve para comparar entre sí, no con las tablas de arriba. Dos vaults: el de `abrir_50k_notas`, notas de ~140 B que son casi puros links, y uno de notas de 1.5 KB con 6 links y 2 o 3 tags. Mediana de 5 a 7 corridas, cada una en su proceso, de `Vault::open_with` hasta que vuelve; en frío, de 3. "Frío" es con los datos de las notas y de la caché fuera de la caché del sistema (`posix_fadvise`), pero con los inodos todavía en memoria: tras un reinicio, los dos casos pagan además esos inodos.

| | 5 k, puros links | 50 k, puros links | 50 k, de 1.5 KB |
|---|---:|---:|---:|
| Antes: cada índice lee y escanea por su cuenta | 225 ms | 2.47 s | 3.95 s |
| Sin caché todavía: una lectura y un scan por nota | 179 ms | 1.80 s | 2.94 s |
| Caché al día | 168 ms | 1.55 s | 1.58 s |
| Antes, frío | 1.37 s | 9.45 s | 10.2 s |
| Caché al día, frío | 97 ms | 1.88 s | 1.62 s |
| Lo que pesan las notas / la caché | 0.7 / 2.4 MB | 6.9 / 24.8 MB | 74 / 39.8 MB |
| Pico de memoria, antes / caché al día | 32 / 33 MB | 285 / 288 MB | 776 / 742 MB |

- **Lo que más se nota es el disco frío**: de 10.2 a 1.6 s. Con el disco caliente, lo que gana depende de cuánto hay que leer y escanear: 2.5 veces con notas de 1.5 KB, 1.6 con las de puros links.
- **Ya no manda leer ni escanear, sino `LinkIndex`.** Por fases, con la caché al día y 50 k notas de 1.5 KB: walk 69 ms, cargar la caché 166 ms, mirar el sello de cada nota 295 ms, **resolver y registrar los links 813 ms**, tags 160 ms.
- La caché guarda el contexto de cada link (hasta 80 bytes a cada lado), así que en notas que son casi puros links pesa más que ellas.
- Reescribirla cuando algo cambió cuesta unos 250 ms con 50 k notas de puros links, en el hilo del vault: no demora la apertura.

Resolver y registrar los links ([#244](https://github.com/alex-glez-felix/metalmind/issues/244)), con la caché al día y 50 k notas de puros links (`abrir_50k_notas_con_cache`), en otro servidor virtual x86_64 de 2 hilos, también con otros procesos corriendo: estos números no se comparan con los 1.55 s de la primera tabla de esta sección. Mediana de 60 aperturas por versión, alternadas, con cronómetros que no viven en el repo:

| Fase de `LinkIndex` | Antes | Después |
|---|---:|---:|
| Armar los nombres (`Names`), un hilo | 236 ms | 227 ms |
| Resolver cada link, un hilo por núcleo | 105 ms | 113 ms |
| Registrar: `by_key`, `incoming` y `notes` | 240 ms | 133 ms |

- **Registrar armaba en un solo hilo dos índices inversos que no dependen uno del otro.** Ahora `by_key` e `incoming` se arman a la vez. El código de las otras dos fases es el mismo; su diferencia se atribuye al ruido.
- Con `divan`, mediana de 6 corridas alternadas por versión: `abrir_50k_notas_con_cache`, de 802 a 695 ms (−13 %; cinco de las seis corridas, entre 682 y 726, y una en 956); `indexar_links` con 50 k, de 550 a 455 ms (−17 %), y con nombres únicos, de 671 a 616 ms (−8 %). Con 5 k notas, abrir no cambia (58 ms).
- **Armar los nombres es ahora la fase más larga, y sigue en un hilo.** Quitar `by_folder` de `Names` y sacar la carpeta de un rango de `all` la baja de 227 a 131 ms, pero sube resolver de 113 a 190 ms, porque cada empate pasa de una búsqueda por hash a una en el árbol. En 2 hilos la suma casi no cambia (340 contra 321 ms, cerca del ruido), así que no se hizo. Con más núcleos, donde resolver se reparte más, podría convenir: no se midió.

Un solo escaneo por nota ([#234](https://github.com/alex-glez-felix/metalmind/issues/234)), con `divan`, mismos benchmarks y misma máquina con GPU, mediana de una corrida con otros procesos corriendo. Abrir el vault con el disco caliente baja por lo de [#241](https://github.com/alex-glez-felix/metalmind/issues/241), no por los lotes:

| | Cada índice lee por su cuenta | Una lectura al abrir | También una en cada lote |
|---|---:|---:|---:|
| `abrir_5k_notas` | 32.1 ms | 30.1 ms | 30.6 ms |
| `abrir_50k_notas` | 422 ms | 403 ms | 405 ms |
| `abrir_50k_notas_con_cache` | — | 397 ms | 395 ms |

- **Lecturas de una nota editada fuera de la app, por lote:** de tres (links, tags e historial) a una, y dos escaneos a uno. Una página de tag sigue escaneándose dos veces: `TagPage` sale del texto y lo que guarda el escaneo no alcanza.
- **Las páginas de tag al abrir sin caché:** de dos lecturas a una. En `abrir_con_tags` (2 000 páginas) no se distingue del ruido.

Título y extracto en la caché ([#248](https://github.com/alex-glez-felix/metalmind/issues/248)): la lista de notas deja de leer las notas y solo mira su `mtime`. En una máquina de escritorio x86_64 con disco local y otros builds corriendo: otra máquina y otro vault de 1.5 KB que la primera tabla (`metalmind_perf::write_vault`, ~2 KB por nota con su frontmatter, y una caché más pesada), así que solo se comparan entre sí. Antes y después de esta rama, con el mismo medidor, que no vive en el repo; mediana de 7 corridas en caliente y de 3 en frío, con dos pasadas alternadas por binario. "La lista" es lo que hace `read_all` antes (leer, escanear y guardar) y `read_modified` después; no incluye armarla, que no cambió.

| Antes / después | 5 k, puros links | 50 k, puros links | 50 k, `write_vault` |
|---|---:|---:|---:|
| Lo que pesa la caché | 2.4 / 3.1 MB | 24.8 / 31.9 MB | 100.6 / 115.9 MB |
| Cargar la caché | 4.4 / 5.2 ms | 33 / 36 ms | 97 / 109 ms |
| Abrir el vault con la caché al día | 32 / 34 ms | 365 / 379 ms | 683 / 709 ms |
| La lista, después de abrir | 5.1 / 1.3 ms | 51 / 14 ms | 142 / 15 ms |
| **Abrir y la lista** | **37 / 35 ms** | **416 / 393 ms** | **825 / 724 ms** |
| **Abrir y la lista, frío** | **41 / 36 ms** | **452 / 404 ms** | **902 / 749 ms** |
| Memoria con la lista plegada | 29 / 31 MB | 250 / 276 MB | 521 / 555 MB |
| Memoria con la lista abierta | 31 / 31 MB | 262 / 278 MB | 544 / 557 MB |

- **En frío, las notas ya no se leen**: la lista pasa de 185 a 15 ms en el vault de `write_vault`, sin importar cuánto pesen las notas. Con este disco y los inodos en memoria, frío y caliente casi no se distinguen en lo nuevo.
- **Abrir el vault sube 3.5–6 %.** Cargar más caché es entre una cuarta parte y la mitad de eso; el resto, sin medir por separado, es armar el índice nuevo. El total hasta ver la lista baja en los tres.
- **La memoria costó más de lo estimado.** El issue esperaba ~400 B por nota y que compartirlo no sumara. Con la lista plegada son 25–34 MB con 50 k notas (530–720 B por nota) que antes no se pagaban, entre 6.5 y 10 % de la memoria del proceso; con ella abierta, todavía 13–16 MB, no cero (2.5–6 %). No separé cuánto es del mapa y del `Arc` y cuánto del reparto del allocator.

## Benchmark de la UI

`cargo bench -p metalmind --bench ui` (`crates/metalmind/benches/ui/`) mide la app real como la usa alguien: lanza el binario `metalmind` de release con el harness del smoke (`crates/metalmind/tests/support`, ver [testing](testing.md)), en un Xvfb propio y nunca en el display del entorno, le teclea con XTest e imprime una tabla en markdown. Necesita lo mismo que el smoke: Xvfb, un driver Vulkan (lavapipe sin GPU) y una fuente monoespaciada. Tarda unos 10 s más la compilación de release y no corre en CI: en la máquina de un runner con lavapipe sus números no se pueden comparar con nada, y compilar la app en release le cuesta más de 10 min sin caché.

**De dónde salen los tiempos.** `metalmind --frame-log ARCHIVO` (oculto en `--help`) escribe una línea por frame presentado (`FrameClock`, `metalmind-ui/src/frames.rs`): `t` desde el arranque del proceso, `cpu` del `render` de la raíz al último `paint` del editor, `present` hasta que vuelve `Window::present` de GPUI (el frame ya fue al renderer; cuándo llega a la pantalla no se ve desde la app), `input` desde la primera tecla que el frame muestra y `keys`, cuántas teclas muestra. El benchmark cuenta las teclas que manda y espera el frame que las muestra todas, así que cada muestra es una tecla y su frame, sin adivinar con pausas. El primer frame es la excepción: GPUI lo dibuja dentro de `open_window` y lo presenta en la siguiente petición de frame del sistema, sin volver a pintar, así que el arranque se mide hasta el primer frame **dibujado** (layout y paint de toda la ventana). Ese primer frame va siempre al log con `RUST_LOG=info` (`primer frame a … ms del arranque`); sin `--frame-log`, medir cuesta tres `Instant::now()` por frame.

**Qué mide.**

- Arranque al primer frame con una nota chica, una de 50 k líneas y una nota dentro de un vault de 5 k notas: 7 arranques por caso en el mismo Xvfb, tras uno que se descarta (el primero de cada Xvfb sale a veces varias veces más lento y a veces no). Antes de medir se hace `sync`, para que la escritura diferida de las notas generadas no caiga encima.
- El primer `space f` en ese vault: se teclea la ruta de una nota y `enter`, y se mide hasta que el título la muestra, desde el benchmark (sondeo de 10 ms).
- Sobre una nota con 200 fórmulas (abajo, "Fórmulas"): el arranque al primer frame y hasta que dejan de llegar frames (las imágenes visibles ya están), 60 `ctrl-d` con las cachés frías y otros 60 con todo en caché, y 60 teclas en Insert en una línea junto a fórmulas y dentro de un bloque de varias líneas.
- Sobre la nota de 50 k líneas, desde la mitad: 60 teclas en Insert, 60 motions en Normal (`j w b k e`) y 60 `ctrl-d`, de a una, cada una con su frame; y una ráfaga de 200 `ctrl-d` mandadas de golpe, como una tecla sostenida.

**Lavapipe no es una GPU.** Sin GPU, el Vulkan de mesa raspa en la CPU, en los mismos núcleos que la app: `present` y el arranque incluyen trabajo que una GPU hace aparte, y el tiempo de fondo (abrir el vault) compite con el render. Los números de esta sección sirven como **referencia relativa** para ver una regresión entre dos corridas en la misma máquina, no como el número contra el presupuesto, que sigue siendo el de la máquina de pruebas con GPU. `cpu` es lo que menos cambia con el driver: es trabajo de la app en el hilo de la UI.

Medido el 2026-10-19, con el markdown con estilo, tres corridas seguidas en una máquina de escritorio x86_64 con Linux, sin usar su GPU (lavapipe en un Xvfb). La máquina no estaba quieta (carga de 12 a 14 por otros procesos): la primera corrida sacó el arranque con archivo chico y con 50 k líneas 55–65 ms más arriba que las otras dos, y las teclas casi no se movieron (0.1 ms de p50). Rango de las tres:

| Medición | p50 | p95 |
|---|---|---|
| Arranque, archivo chico | 109–166 ms | 115–251 ms |
| Arranque, 50 k líneas | 162–233 ms | 168–251 ms |
| Arranque, en un vault de 5 k notas | 187–192 ms | 190–209 ms |
| Primer `space f`, ruta y `enter`, vault de 5 k notas | 31–41 ms | 42 ms |
| Tecla en Insert, de la tecla al frame / CPU | 0.95–1.02 / 0.75–0.79 ms | 1.10–1.24 / 0.86–0.97 ms |
| Tecla en Normal, de la tecla al frame / CPU | 0.86–0.89 / 0.72–0.74 ms | 0.97–0.99 / 0.80–0.83 ms |
| `ctrl-d`, de la tecla al frame / CPU | 1.49–1.57 / 1.34–1.42 ms | 1.69–1.78 / 1.54–1.64 ms |
| Ráfaga de 200 `ctrl-d`: CPU por frame | 1.05–1.07 ms | 1.15–1.22 ms |

Lo que encontró:

- El vault se abre antes de la ventana (`gui::prepare`), así que el arranque en un vault de 5 k notas paga `Vault::open`: ~80 ms más que con una nota sola (en las dos corridas sin el pico), y la fila "Abrir el vault" da 39 ms con `divan`. Lo demás de esa diferencia (el árbol del panel con 5 k notas en el primer frame, lavapipe en los mismos núcleos) no está separado. A cambio, el primer `space f` ya no espera nada: 31–41 ms con la ruta tecleada entera.
- Una nota de 50 k líneas suma ~55 ms al arranque (en las dos corridas sin el pico).
- El markdown con estilo (headings con su tamaño, código, links, tags) no movió el CPU por frame: la misma nota, que tiene de todo eso, daba 0.77 ms por tecla en Insert y 1.38 ms por `ctrl-d` justo antes, en la misma máquina, y ahora da 0.75–0.79 y 1.34–1.42 ms.
- Cada tecla se pinta en su propio frame también en ráfaga: 200 `ctrl-d` dan 200 frames, ~1.2 ms cada uno, sin acumular teclas pendientes.
- `ctrl-d` cuesta casi el doble que una tecla en Insert (~1.4 contra ~0.77 ms de CPU): entra media pantalla de líneas que GPUI no tenía en caché y les da forma, cuando una tecla en Insert solo cambia una. Sigue lejos de los 4 ms.
- Ninguna fila de la ventana necesita hoy una guarda en CI: la p50 de las teclas y del CPU por frame queda a menos de la mitad de su objetivo aun con el render en la CPU, y el arranque solo vale en la máquina de pruebas. La guarda del render en el CI cuenta instrucciones de la tecla al frame sin ventana (capa 2, [#72](https://github.com/alex-glez-felix/metalmind/issues/72)).

Para comparar un cambio en la UI, la misma máquina antes y después:

```sh
cargo bench -p metalmind --bench ui > antes.md
# cambios…
cargo bench -p metalmind --bench ui > despues.md
```

`cargo bench --workspace` lo incluye; sin Xvfb o sin driver, `--exclude metalmind`.

### `:g` y `:normal`

Sus filas se midieron el 2026-10-25 en un contenedor x86_64 de CI, más lento que la máquina de escritorio: ahí `main` daba, en 50 k, 202 / 304 / 266 / 316 ms en `:g/nota/d`, `:g/^/m0`, `:g/nota/s/nota/apunte/` y `:%norm Ax`, contra 126 / 167 / 144 / 165 ms en la de escritorio. Como en vim, cada línea corre su comando como una edición aparte; lo que bajó ([#66](https://github.com/alex-glez-felix/metalmind/issues/66)) es lo que cuesta cada una. Cada consulta al rope lo recorre desde la raíz y cuesta cerca de 1 k instrucciones en 50 k líneas: una edición recorría el rope unas veinte veces y ahora de tres a cinco (un `Spot` da carácter, línea y columna de un offset en un recorrido), y una línea de texto, uno o dos. El keymap mira solo los bindings que empiezan con la tecla, y `:normal` con rango no calcula la columna buscada en cada línea (vim tampoco). En instrucciones, `:g/^/m0` y `:%norm Ax` en 5 k bajaron un 36 y un 57 % (`metalmind-perf` `instrucciones`), y de paso una tecla en Insert en 50 k, un 47 %.

## El finder y la paleta

El picker (`metalmind-ui/src/picker/`) no filtra en el hilo de la UI: cada tecla manda la búsqueda al executor de fondo de GPUI, de a una a la vez y con la consulta versionada. Lo que vuelve de una versión vieja se descarta, y si se teclea mientras corre una, al terminar se busca solo lo último. Así los 8 ms del prompt son un tope de latencia, no de bloqueo: con 50 k rutas la UI sigue respondiendo aunque la búsqueda tarde. Lo único que corre en el hilo de la UI es la búsqueda de un `enter` que llega antes que los resultados (la que se está esperando) y las posiciones de las letras que coinciden, solo para las filas visibles de la lista virtual (`FuzzyMatcher::positions`). Guardar las notas recientes va en un hilo propio; el vault lo abre el arranque, antes de la ventana (fila "Abrir el vault").

## La búsqueda de texto

`space /` lanza una búsqueda de `metalmind-search` en cada tecla, y empezar una cancela la anterior **esperando a sus hilos**. Hecho en el hilo de la UI no cabía: con la búsqueda de una palabra que está en casi todas las notas corriendo y una nota abierta de 5 k líneas con cambios, la tecla tardaba 5.6 / 7.5 ms de mediana con 5 k / 50 k notas, con picos de 30 ms (medido el 2026-10-18, la misma máquina de escritorio x86_64). Por eso la UI solo valida el patrón y lo manda a un hilo propio, que cancela, busca en las notas abiertas y lanza la nueva; si llegan varias teclas mientras cancela, salta a la última. Los resultados vuelven versionados y lo viejo se descarta, como en el picker difuso. Así, los 8 ms son un tope de latencia hasta que la búsqueda nueva arranca, no de bloqueo: la UI nunca espera a la búsqueda.

## Fórmulas

Las fórmulas (08 §10) se miden con `metalmind_perf::math_note(200)`: 200 fórmulas distintas, cada una con su número, dos de cada tres en línea y el resto en bloque, una de cada cuatro partida en varias líneas. Medido el 2026-10-19 en la misma máquina de escritorio x86_64; las filas de la ventana, con lavapipe en un Xvfb (carga de 4 a 6 por otros procesos) y en la misma corrida que las de la nota de 50 k líneas, que quedaron como antes de las fórmulas.

| Medición (200 fórmulas) | p50 | p95 |
|---|---|---|
| Arranque al primer frame | 111 ms | 112 ms |
| Arranque hasta pintar las fórmulas visibles | 134 ms | 156 ms |
| `ctrl-d`, caché fría: de la tecla al frame / CPU | 0.94 / 0.58 ms | 1.54 / 0.99 ms |
| `ctrl-d`, caché caliente: de la tecla al frame / CPU | 0.73 / 0.63 ms | 1.09 / 0.96 ms |
| Tecla en Insert en una línea junto a fórmulas: de la tecla al frame / CPU | 0.82 / 0.69 ms | 1.05 / 0.84 ms |
| Tecla en Insert dentro de un bloque de varias líneas: de la tecla al frame / CPU | 0.73 / 0.52 ms | 0.91 / 0.61 ms |

Lo que encontró:

- **El primer frame no espera ninguna imagen**: cuesta lo mismo que el de una nota chica (111 contra 107 ms). Mide las fórmulas que se ven (~33 µs cada una la primera vez: parsear, componer y validar con RaTeX) y reserva su lugar; las imágenes llegan del fondo en los frames que siguen, y a los 134 ms están todas las visibles.
- **El scroll no paga el pintado**: con la caché fría, cada `ctrl-d` mide las fórmulas que entran y manda a pintar sus imágenes al fondo; la tecla queda bajo 1 ms de p50, como con la caché caliente. La CPU por frame de la caché fría sale incluso menor: con la imagen todavía en camino, ese frame pinta un hueco.
- **Escribir dentro de un bloque** cambia su LaTeX en cada tecla: se mide de nuevo (µs) y se pinta otra vez en el fondo; la tecla no lo espera. Una tecla en una línea junto a fórmulas no toca ninguna.
- **Memoria**: el layout se guarda en em, sin color, en dos generaciones de 4 096 fórmulas; las imágenes, con tope de 32 MB (una fórmula ocupa ~29 KB a escala 1 y ~115 KB a escala 2, 08 §5), y lo que sale de la caché se suelta del atlas de GPUI.
- El rasterizador propio de la `DisplayList` que dejaba abierto 08 §7 no hizo falta: pintar va en el fondo y cuesta 0.12 ms por fórmula.

## El CI

> **Decisión de Alex (2026-10-19):** el CI se queda en los **runners gratis de GitHub** (nada de Blacksmith ni runners de pago) y **prefiere un CI lento a una app lenta**. Las guardas no se aflojan para que el CI tarde menos: si contar instrucciones en cada PR lo hace más lento, se paga en tiempo de CI.

Por eso las guardas del CI cuentan instrucciones y no miden tiempo: en un runner compartido el reloj varía más que las regresiones que se quieren atrapar, y contar no depende de la máquina. valgrind se instala con `apt-get` en cada job que lo usa (`test` e `instrucciones`), sin caché de apt: `awalsh128/cache-apt-pkgs-action` ahorraba unos segundos, pero cuando apt falló guardó una caché vacía y la restauraba en cada corrida (#283). Lo que costó, en una PR del 2026-10-19 contra la anterior sin estas guardas: el job `test` pasó de 6 a 20 min (la suite, de 249 a 976 s, casi todo bajo callgrind) e `instrucciones` de 3.5 a 18.5 min, compilando GPUI en release sin caché, que en `main` queda guardado.

## Tres capas contra regresiones

### 1. Benchmarks de tiempo (`divan`, local)

`cargo bench -p <crate>` en `metalmind-buffer`, `metalmind-vim`, `metalmind-syntax`, `metalmind-search`, `metalmind-vault` y `metalmind-ui` (solo los modelos, sin ventana: `--bench file_tree`, `--bench picker`, `--bench text_search` y `--bench formulas`). Son los números de la tabla, salvo las filas de la ventana, que salen del [benchmark de la UI](#benchmark-de-la-ui). Se sigue con `divan` (elegido en M2, 03 §6): menos dependencias que `criterion` y sin harness que configurar. Lo que muta el estado (teclas de vim, ediciones) arma una nota nueva antes de cada iteración (`with_inputs`, fuera de la medición) y corre una iteración por muestra.

No sirven para CI: en los runners de GitHub el tiempo de pared varía más que las regresiones que se quieren atrapar.

### 2. Conteo de instrucciones en cada PR (`gungraun`, CI)

Tres benchmarks `instrucciones` cuentan instrucciones con callgrind para lo del presupuesto que corre en un hilo sobre datos en memoria. El conteo es determinista: la misma entrada da el mismo número en cada corrida, haya o no otros procesos.

- `metalmind-perf/benches/instrucciones.rs`, el núcleo: una tecla en Insert, `dd`, `ciw`, `.`, `100@a`, `:%s`, `:g/^/m0`, `:%norm Ax`, `/` sin resultado, el scan (normal, patológico y con fórmulas), el estilo de las líneas tras una tecla, el finder, la búsqueda de texto en una nota en memoria y editar y deshacer en el buffer.
- `metalmind-vault/benches/instrucciones.rs`, los índices, con 5 k notas: un cambio del watcher en el de links (modificar una nota, crear una cuyo nombre usan 300 links), clonarlo, los planes de renombre (una nota, una carpeta), `gd`, nombrar 50 notas para completar `[[` y los tags (consulta con descendientes, panel entero y en focus, candidatos de `#`, plan de renombre y clonarlos). Abrir el vault (disco, varios hilos) y armar el índice de links, que reparte el scan en un hilo por núcleo, van en la preparación: gungraun solo cuenta el hilo de la función medida. Que armar el índice siga lineal lo cuentan, con todos sus hilos, las pruebas de complejidad.
- `metalmind-ui/benches/instrucciones.rs`, los modelos (una tecla en el finder con 5 k rutas, el árbol del panel, medir las fórmulas en frío y en caliente, pintar las 22 del spike, `space /`) y **el editor de la tecla al frame** ([#72](https://github.com/alex-glez-felix/metalmind/issues/72)): la ventana de verdad (`metalmind_ui::open_window`) en la plataforma de pruebas de GPUI (`HeadlessAppContext`), sin display ni GPU, con el sistema de texto que GPUI usa en Linux (cosmic-text con las fuentes del sistema), así que el layout le da forma a cada línea como en la app. Cuenta el primer frame (nota de 50 k líneas, nota con 200 fórmulas, nota densa en marcado, nota en un vault de 5 k notas) y una tecla con su frame (Insert, `j` y `ctrl-d` a la mitad de 50 k líneas; `ctrl-d` con 200 fórmulas y la caché fría; `j` y `ctrl-d` en la densa): el motor de vim, `render`, layout y `paint`. No cuenta `present` ni la GPU, ni las imágenes de las fórmulas, que se pintan después en el fondo.

La búsqueda de texto en el vault no entra: lee el disco con varios hilos. Que el render no dependa del largo de la nota lo vigila además una prueba de complejidad (capa 3): una tecla en Insert y un `ctrl-d` cuestan lo mismo con 5 k que con 80 k líneas.

`gungraun` 0.20 y no `iai-callgrind`: es el mismo proyecto renombrado; `iai-callgrind` se quedó en 0.16.1 (julio de 2025) y `gungraun` sigue publicando (0.20.0, septiembre de 2026, MIT o Apache-2.0; revisado en crates.io el 2026-10-19).

El job `instrucciones` de `.github/workflows/perf.yml`:

- **La referencia de `main` no se guarda: se mide.** En una PR, `HEAD` es el merge con la base y `HEAD^1` es la base. El job corre los benchmarks en la base (`--save-baseline=base`) y luego en la PR (`--baseline=base`), en el mismo runner. Guardar el número de `main` en un caché o un artefacto no sirve: el conteo depende de las extensiones del CPU, porque `memchr` y `ropey` eligen su implementación SIMD al arrancar, y dos runners de GitHub no siempre tienen el mismo CPU. Cada crate se mide en su propio `cargo bench`: compilados juntos, las features de las dependencias compartidas se unifican con las dev-dependencies de los otros (las de GPUI de `metalmind-ui`), y en la primera corrida eso subió entre 12 y 29 % el conteo de `dd`, `ciw` y `.` sin tocar su código. La base se compila en el mismo `target` que la PR, así que las dependencias (GPUI incluido) se compilan una vez. Cargo decide si un crate del workspace está al día por fechas y con rutas relativas al crate: tras medir la base, el job toca (`touch -c`) los archivos que cambia la PR, para que queden más nuevos que lo que compiló la base; si no, mediría el binario de la base dos veces.
- **Falla si un benchmark sube más del 5 % en instrucciones.** El límite está en el código de cada benchmark (`metalmind_perf::MAX_INSTRUCTION_REGRESSION`, en el `main!`), no en el workflow, porque no es el mismo para todos. Repetir la corrida en la misma máquina mueve el conteo menos de 1 % en casi todos (0.024 % en el núcleo; la semilla de los `HashMap` cambia por proceso), así que el 5 % es margen para regresiones de verdad y deja pasar cambios chicos de unos cientos de instrucciones. Una regresión del 5 % es chica para un usuario, pero 4 PRs de 5 % son un 22 %: el límite es para que cada subida se vea y se discuta cuando aparece.
- **Todos tienen 5 %, también los del índice de links.** Le pasaban los archivos a `LinkIndex::from_texts` en el orden de un `HashMap` con la semilla de cada proceso: el orden de inserción cambiaba la forma de los `BTreeSet` del índice, y con ella lo que cuesta tocarlos (en 24 corridas, un cambio del watcher en una nota varió 5.5 %; el plan de renombre de una nota, 2.3 %; `gd`, 2.2 %). Con un `HashMap` de claves fijas (`BuildHasherDefault<DefaultHasher>`) el orden sigue sin ser el alfabético, como el del vault, pero es el mismo en cada corrida: en 12 corridas, el que más varió fue mover una carpeta con nombres únicos, 1.6 %; el del watcher, 0.2 %.
- **El índice de tags se llena en orden de ruta.** Sin ordenar, llenaba sus árboles en el orden del `HashMap` del vault, y su forma cambiaba lo que cuesta buscar en ellos: en 14 corridas del CI, el plan de renombre llegó a variar 2.9 % contra su base. Con las notas ordenadas, el mismo binario varía 0.01 % entre 2 corridas del CI y 0.03 % entre 3 locales (de la menor a la mayor). Lo que queda en las 3 locales, 0.3 % en el panel, es la semilla de los `HashMap` de `tally` y del índice.
- **Una regresión justificada** (una función nueva que cuesta lo que cuesta) se acepta poniendo la etiqueta `rendimiento-aceptado` en la PR: el job vuelve a correr, reporta la diferencia y no falla por una regresión (código de salida 3 de gungraun); cualquier otro error sí lo hace fallar. La justificación va en la descripción de la PR.
- **Corre si cambia algo medido**: `metalmind-buffer`, `-vim`, `-syntax`, `-search`, `-vault`, `-config` (el tema), `-ui`, `-perf`, `Cargo.toml`, `Cargo.lock`, el toolchain o el propio workflow; más `metalmind-keymap` (los atajos que despacha el benchmark del editor); y en `main` con los mismos filtros para dejar el caché de compilación (`prefix-key: v3-perf`, con GPUI en release). Una PR que solo toca la documentación o el binario no lo paga.
- Si la PR cambia un benchmark, se compara el de la base con el de la PR, que ya no miden lo mismo: la diferencia de ese benchmark no significa nada y la etiqueta es la salida. Un benchmark nuevo, o un crate cuyo benchmark la base no tiene, solo se corre.

Conteos del 2026-10-19 en un runner `ubuntu-latest` de GitHub (valgrind 3.22, x86_64). Sirven para leer órdenes de magnitud: el job compara contra la base en el mismo runner, y en otra máquina el mismo benchmark da otro número (en una de escritorio, un cambio del watcher en una nota da 45 k).

| Benchmark | Instrucciones |
|---|---|
| Insertar un carácter en el buffer, 5 k / 50 k | 19.6 k / 31.7 k |
| Undo + redo en 50 k | 25.7 k |
| Tecla en Insert, 5 k / 50 k | 24.3 k / 35.5 k |
| `dd` / `ciw` / `.` en 5 k | 48.1 k / 342 k / 136 k |
| `100@a` en 5 k | 36.9 M |
| `:%s` en 5 k | 108.9 M |
| `/` sin resultado en 50 k | 6.1 M |
| Scan 5 k / 50 k | 15.9 M / 158.7 M |
| Scan patológico: `#` / `[[` / títulos / backticks / 1 MB / `$` | 8.3 M / 4.1 M / 5.6 M / 29.1 M / 50.9 M / 1.6 M |
| Scan de una nota con 200 fórmulas | 647 k |
| Estilo tras una tecla en un párrafo, 5 k / 50 k | 189 k / 578 k |
| Finder 5 k / 50 k (ordenar todas las coincidencias) | 18.9 M / 187.8 M |
| Texto completo en una nota de 5 k: palabra frecuente / sin resultado | 12.4 M / 459 k |
| Índice de links, un cambio del watcher: modificar una nota / crear una que empata | 353 k / 4.3 M |
| Clonar el índice de links, 5 k | 43.7 M |
| Plan de renombre: una nota / una carpeta con nombres repetidos / únicos | 752 k / 548.7 M / 191.4 M |
| `gd` en una nota de 5 k líneas / nombrar 50 notas para `[[` | 16.7 M / 3.0 M |
| Tags, 5 k: consulta / panel entero / en focus / candidatos de `#` / plan de renombre / clonarlos | 9.8 M / 16.4 M / 19.2 M / 12.6 M / 1.0 M / 25.0 M |
| Finder: una tecla con 5 k rutas, peor consulta, y las 12 filas visibles | 17.9 M |
| Árbol, 5 k: armarlo todo abierto / abrir y cerrar una carpeta / filtrar y quitar el filtro / rename de 10 carpetas | 2.2 M / 5.8 M / 60.7 M / 7.0 M |
| Fórmulas: medir las 200 en frío / en caliente / pintar las 22 | 103.3 M / 104 k / 81.0 M |
| `space /`: tecla con una búsqueda corriendo (hilo de la UI) / recibir un lote de 50 | 354 k / 547 k |
| Editor, primer frame: nota de 50 k líneas / 200 fórmulas / vault de 5 k notas | 47.4 M / 35.2 M / 54.2 M |
| Editor, de la tecla al frame en 50 k líneas: Insert / `j` / `ctrl-d` | 18.9 M / 18.0 M / 23.0 M |
| Editor, `ctrl-d` con 200 fórmulas y la caché fría | 20.6 M |

El render cuesta ~18 M instrucciones por tecla en Insert, 500 veces lo que cuesta el motor de vim (35 k): casi todo es GPUI dándole forma y pintando las líneas de la ventana. Entre dos corridas sin cambios en la UI, los del editor variaron 0.7 % o menos.

**Al escribir un benchmark.** gungraun prende la cuenta al entrar en la función medida y la apaga al salir (`--toggle-collect`), y eso tiene tres trampas, las tres encontradas al escribir estos:

- **Solo cuenta ese hilo.** Lo que se reparte en otros hilos (`thread::scope`, el walk del vault) no entra: va en la preparación, y su crecimiento lo vigila una prueba de complejidad, que sí cuenta todos los hilos.
- **Un closure escrito dentro de la función medida la apaga.** El nombre de lo que lo recibe (`LinkIndex::apply::<…::links_cambio_del_watcher::{closure}>`) contiene el de la función medida, y callgrind la cuenta como otra entrada: la cuenta se apaga ahí adentro. Un cambio del watcher daba 244 instrucciones en vez de 3.2 M. El closure va en una función aparte.
- **Lo que se suelta adentro cuenta.** La función devuelve lo que recibió (`black_box((resultado, entrada))`) para que se suelte afuera: soltar el índice de 5 k notas dentro del plan de renombre de una nota daba 87 M instrucciones en vez de 131 k.

Si un conteo no cuadra con el tiempo del benchmark `divan` del mismo caso, se mira con `callgrind_annotate` qué funciones entraron.

**Correrlo en local.** Hacen falta `valgrind`, `gungraun-runner` de la misma versión que `gungraun` (`cargo binstall gungraun-runner@0.20.0`, o el binario de su release) y, para `metalmind-ui`, lo que GPUI necesita para compilar y una fuente monoespaciada ([Primeros pasos](GETTING-STARTED.md#correr-metalmind)):

```sh
medir() { for p in metalmind-perf metalmind-vault metalmind-ui; do cargo bench -p "$p" --bench instrucciones -- "$@"; done; }
git switch main && medir --save-baseline=antes
git switch mi-rama && medir --baseline=antes
```

Cada crate en su propio `cargo bench`, como en el CI (ver arriba). Contra una línea base, el límite de cada benchmark se aplica también en local.

Un solo crate o un solo benchmark: `cargo bench -p metalmind-ui --bench instrucciones -- '*editor_ctrl_d*'` (el filtro es un patrón con `*`). gungraun limpia el entorno del benchmark: con valgrind instalado fuera de las rutas del sistema, `-- --env-clear=false`. `cargo bench --workspace` incluye estos benchmarks; sin valgrind fallan, y los de tiempo se corren por crate (`cargo bench -p metalmind-vim`).

**La línea base.** No hay un número guardado que actualizar: la referencia de cada PR es su base, medida en el mismo runner, y al mergear, `main` pasa a ser la base de la siguiente. En local, la línea base es la que se guarda con `--save-baseline=<nombre>` (en `target/gungraun`); se rehace corriendo otra vez con el mismo nombre. La tabla de conteos de arriba es para leer, no la usa nadie: se actualiza a mano, con los números del job y la fecha, cuando cambian.

**Cuando falla.** La salida del job dice qué benchmark subió y cuánto (`Ir: … (+7.31%)`). Primero se reproduce en local con los comandos de arriba; lo que cambió se ve con `callgrind_annotate` sobre los `callgrind.*.out` de ese benchmark en `target/gungraun/` (de la base y de la rama). Si la subida es un error, se arregla la causa; si es el costo justo de algo nuevo, va la etiqueta `rendimiento-aceptado` y la justificación con números en la PR. Nunca se sube un límite para que pase una PR. Si un benchmark resulta ruidoso (varía más de 1 % entre corridas de la misma máquina), se busca de dónde sale la diferencia con `callgrind_annotate` sobre la corrida más barata y la más cara, y se quita de la preparación (un orden que depende de la semilla de un `HashMap`, de hilos, del reloj). El límite no se sube.

### 3. Pruebas de complejidad (`cargo nextest`, en cada PR)

Lo que puede volverse cuadrático sin que ningún benchmark de tamaño fijo lo note (el scanner y el estilo de las líneas, la búsqueda, `:s`, el índice del vault, el de links y el de tags, los lotes de ediciones, el recorte de las filas del finder) tiene un test `complexity.rs` (o `…_lineal` en los tests unitarios) que corre la operación con tamaño N y **16N** y compara **instrucciones**, contadas con callgrind:

- El paso es ×16 y no ×4 porque con ×4 un `N^1.5` da ×8, justo entre lineal (×4) y cuadrático (×16), y ningún umbral lo separa de lo lineal con margen. No es teórico: las rachas de backticks sin pareja de largos 1…k miden k² bytes y el código anterior al arreglo costaba k³, o sea `N^1.5` en bytes, y con ×4 pasaba.
- `metalmind_perf::assert_linear` falla si 16N cuesta más de **×32** lo que N. Lineal da ×16; lo peor que se ve en verde son los tags de `metalmind-vault` (×20–×22, `N log N`). `N^1.5` da ×64 y cuadrático ×256: ×32 deja ×1.5 de margen hacia arriba de lo que hay y ×2 hacia abajo de `N^1.5`. Con tiempo el umbral era ×40, porque la caché en contra subía los tags a ×30.
- `metalmind_perf::assert_flat` es para lo que no debería depender del tamaño, como una tecla: falla con más de **×4** (constante ×1, lineal ×16). Hoy lo más alto es una tecla en Insert del motor de vim, ×1.8.
- **Cómo cuenta.** Cada tamaño corre en un proceso aparte: el mismo binario de tests, bajo `valgrind --tool=callgrind`, solo esa prueba (`--exact`) y solo esa medición (`METALMIND_CRECIMIENTO`). La entrada se arma fuera de la cuenta y la cuenta abarca todos los hilos de la operación (dos client requests de callgrind que vuelcan justo antes y justo después; no dependen de que valgrind entienda los símbolos del binario, con `--dump-after` y un patrón de nombre el conteo se quedaba sin volcado según cómo quedara el binario), así que también vale para la búsqueda de texto, que recorre el vault con varios hilos. Los dos tamaños corren a la vez y la prueba ocupa dos hilos de nextest (`threads-required` en `.config/nextest.toml`).
- **Por qué instrucciones.** Con tiempo de reloj había que alternar hasta 11 corridas, quedarse con la más rápida y correr las pruebas de a una, porque con más pruebas que núcleos se repartían la CPU y la proporción salía inflada (los tags llegaron a ×41 en el CI). Contar instrucciones da el mismo número con la máquina cargada o no: las pruebas vuelven a correr en paralelo con todo lo demás y un solo conteo por tamaño basta. Lo que no ve es la caché; para eso están los benchmarks de tiempo.
- **Necesita valgrind** en el PATH y, para compilar cualquier test del workspace, `clang`: `metalmind-perf` usa `valgrind-requests` (del proyecto de `gungraun`, sin `unsafe` nuestro), que al compilar genera sus bindings con bindgen desde los headers de valgrind.
- **Necesita valgrind** en el PATH. Sin él, cada prueba sale como ignorada (`cfg(valgrind_available)`, del `build.rs` del crate, como el oráculo de nvim), nunca en verde; el job `test` del CI lo instala y falla si no está. Bajo callgrind todo corre unas 50 veces más lento: la más lenta tarda ~100 s en una máquina de escritorio y ~110 s en el CI. El tope de nextest para estas pruebas es de 10 min; una que se volvió cuadrática falla ahí.
- La prueba imprime los dos conteos y la proporción (`de n = 2000 a 16n: 52783040 → 1126588582 instrucciones, ×21.34`); nextest lo muestra si falla, o siempre con `--success-output final`.

Comprobado, cuando medían tiempo, revirtiendo los dos arreglos cuadráticos que encontró la revisión en `metalmind-syntax`: sin el de los títulos `(` sin cerrar, ese test da ×253; sin el de las rachas de backticks fallan tres (rachas ×60, línea de 1 MB ×106, títulos ×256). Un caso que hoy no cumple queda con `#[ignore = "…#issue"]` hasta que se arregle, y el `ignore` se quita en el PR del arreglo.

Contar instrucciones destapó una prueba que con tiempo pasaba sin medir nada: `a_key_costs_the_same_in_a_long_note` tecleaba en la línea del medio, que con 1 000 líneas es un párrafo y con 16 000 la apertura de una cerca de código. En instrucciones daba ×0.01: 31 M con 1 000 líneas contra 0.4 M con 16 000. Ahora teclea en la primera línea de párrafo desde la mitad (×0.34: los párrafos miden 21 y 11 líneas), y una tecla que creciera lineal daría ×5.4 y fallaría.

## Al cambiar algo

- Operación nueva que corra en cada tecla o sobre todo el buffer o el vault: su fila en la tabla, su benchmark `divan`, y si recorre algo que crece, su prueba de complejidad. Si está en el camino de cada tecla o es de las filas del presupuesto, también en el `instrucciones.rs` de su crate (`metalmind-perf` para el núcleo, `metalmind-vault`, `metalmind-ui`).
- Cambio en cómo se pinta el editor (`metalmind-ui/src/editor`) o en lo que corre al arrancar: el job `instrucciones` lo compara solo; el benchmark de la UI, antes y después en la misma máquina, da el tiempo con un driver de verdad.
- Al tocar un número de la tabla, se actualiza con la fecha y el tipo de máquina en términos genéricos.
