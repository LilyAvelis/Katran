//! Single catalogue for Actions, shortcuts, grouping and dispatch validation.
use crate::{
    Command,
    interaction::{Interaction, View},
};
#[derive(Clone, Copy, Debug)]
pub struct Definition {
    pub id: &'static str,
    pub label: &'static str,
    pub default_binding: &'static str,
    pub rebindable: bool,
    pub group: &'static str,
    pub in_palette: bool,
}

/// Stable presentation order for Actions. Command IDs and shortcut defaults
/// remain independent of menu layout.
pub fn palette_order(id: &str) -> usize {
    const ORDER: &[&str] = &[
        "paste_previous",
        "copy",
        "copy_text",
        "preview",
        "open",
        "apply_text_draft",
        "show_text_vault",
        "move_to_pages",
        "open_pages_vault",
        "open_with",
        "rename",
        "toggle_pin",
        "tag_menu",
        "quicklook",
        "reveal",
        "search_image_google_lens",
        "create_image_collection",
        "save",
        "delete",
        "video_pause",
        "capture_video_frame",
        "extract_video_audio",
        "upscale_remacri_x2",
        "upscale_remacri_x4",
        "upscale_realesrgan_x2",
        "upscale_realesrgan_x4",
        "translate_image_ja",
        "translate_image_zh",
        "translate_image_zh_hant",
        "translate_image_ko",
        "transfer_copy",
        "transfer_selection",
        "add_to_katran",
        "shelf_search",
        "search_with_ai",
        "select_all",
        "tab_toggle",
        "toggle_pinned_view",
        "refresh",
        "gallery",
        "list",
        "details",
        "collection_fullscreen",
        "density_less",
        "density_more",
        "pinned_move_up",
        "pinned_move_down",
        "use_as_background",
        "use_as_desktop_wallpaper",
        "use_as_video_background",
        "use_as_video_desktop_wallpaper",
        "use_as_video_desktop_wallpaper_silent",
        "settings",
        "tabs_settings",
        "capture",
        "cleanup",
        "restart",
        "quit",
    ];
    ORDER
        .iter()
        .position(|candidate| *candidate == id)
        .unwrap_or(ORDER.len())
}

pub fn palette_group(id: &str, fallback: &'static str) -> &'static str {
    match id {
        "video_pause" | "capture_video_frame" | "extract_video_audio" => "Видео",
        "upscale_remacri_x2"
        | "upscale_remacri_x4"
        | "upscale_realesrgan_x2"
        | "upscale_realesrgan_x4"
        | "translate_image_ja"
        | "translate_image_zh"
        | "translate_image_zh_hant"
        | "translate_image_ko" => "AI Commands",
        "paste_previous"
        | "copy"
        | "copy_text"
        | "preview"
        | "open"
        | "apply_text_draft"
        | "show_text_vault"
        | "move_to_pages"
        | "open_pages_vault"
        | "open_with"
        | "rename"
        | "toggle_pin"
        | "tag_menu"
        | "quicklook"
        | "reveal"
        | "search_image_google_lens"
        | "create_image_collection"
        | "save"
        | "delete" => "Выбранное",
        "transfer_copy" | "transfer_selection" | "add_to_katran" => "Полка ↔ Folder",
        "shelf_search" | "search_with_ai" | "select_all" | "tab_toggle" | "toggle_pinned_view"
        | "refresh" => "Навигация и выделение",
        "gallery"
        | "list"
        | "details"
        | "collection_fullscreen"
        | "density_less"
        | "density_more" => "Отображение",
        "pinned_move_up" | "pinned_move_down" => "Закреплённые",
        "use_as_background"
        | "use_as_desktop_wallpaper"
        | "use_as_video_background"
        | "use_as_video_desktop_wallpaper"
        | "use_as_video_desktop_wallpaper_silent" => "Оформление",
        "settings" | "tabs_settings" | "capture" | "cleanup" | "restart" | "quit" => "Приложение",
        _ => fallback,
    }
}

pub fn palette_label(id: &str, fallback: &'static str) -> &'static str {
    match id {
        "paste_previous" => "Вставить в предыдущее окно",
        "copy" => "Копировать выбранное",
        "preview" => "Открыть просмотр / вернуться на полку",
        "open" => "Открыть выбранное",
        "quicklook" => "Просмотреть через QuickLook",
        "save" => "Сохранить выбранное в папку…",
        "delete" => "Удалить выбранное…",
        "refresh" => "Обновить содержимое",
        "folder_standard" => "Открыть стандартные папки",
        "gallery" => "Галерея",
        "list" => "Поток",
        "details" => "Мини-поток",
        "density_less" => "Увеличить карточки",
        "density_more" => "Уменьшить карточки",
        "pinned_move_up" => "Поднять в порядке закреплённых",
        "pinned_move_down" => "Опустить в порядке закреплённых",
        "use_as_background" => "Использовать как фон Катрана",
        "use_as_desktop_wallpaper" => "Использовать как обои рабочего стола",
        "use_as_video_background" => "Использовать как видеофон Катрана",
        "use_as_video_desktop_wallpaper" => "Передать в Wallpaper Engine",
        "use_as_video_desktop_wallpaper_silent" => "Передать в Wallpaper Engine без звука",
        "cleanup" => "Повторить очистку кэша",
        _ => fallback,
    }
}

pub fn palette_terms(id: &str) -> &'static str {
    match id {
        "extract_video_audio" => "видео звук аудио дорожка извлечь video audio track extract",
        "collection_fullscreen" => {
            "полный экран полноэкранный коллекция bull fullscreen full screen"
        }
        "create_image_collection" => {
            "собрать разобрать коллекция изображения картинки bull pack unpack collection images"
        }
        "create_bs_collection" => "bs собрать распаковать объединить файлы pack unpack merge files",
        "search_image_google_lens" => {
            "google lens поиск изображение картинка фото search image reverse visual"
        }
        "translate_image_ja" => {
            "перевести перевод японский манга изображение translate Japanese manga OCR AI"
        }
        "translate_image_zh" => {
            "перевести перевод китайский упрощенный изображение translate Chinese simplified OCR AI"
        }
        "translate_image_zh_hant" => {
            "перевести перевод китайский традиционный 繁體中文 traditional chinese zh-hant OCR AI"
        }
        "translate_image_ko" => "перевести перевод корейский изображение translate Korean OCR AI",
        "upscale_remacri_x2"
        | "upscale_remacri_x4"
        | "upscale_realesrgan_x2"
        | "upscale_realesrgan_x4" => "увеличить изображение картинку разрешение upscale image ai",
        "video_pause" | "capture_video_frame" => {
            "видео кадр пауза продолжить буфер images video frame pause resume snapshot clipboard"
        }
        "copy" | "copy_text" | "paste_previous" => "буфер clipboard копия вставить",
        "transfer_copy" | "transfer_selection" | "add_to_katran" | "save" => {
            "папка folder импорт перенос копия"
        }
        "use_as_background"
        | "use_as_video_background"
        | "use_as_desktop_wallpaper"
        | "use_as_video_desktop_wallpaper"
        | "use_as_video_desktop_wallpaper_silent" => "фон background обои desktop wallpaper видео",
        "quit" => "выход закрыть",
        "restart" => "перезапуск перезагрузить",
        "quicklook" | "preview" => "просмотр превью preview",
        "toggle_pinned_view" | "pinned_move_up" | "pinned_move_down" => "pin pinned закрепить",
        "sort_tags" => "теги метки tags tag order порядок",
        _ => "",
    }
}

/// English presentation metadata for the same stable action IDs.
pub fn english_group(id: &str, fallback: &'static str) -> &'static str {
    match palette_group(id, fallback) {
        "Выбранное" => "Selection",
        "Полка ↔ Folder" => "Shelf ↔ Folder",
        "Навигация" => "Navigation",
        "Навигация и выделение" => "Navigation and selection",
        "Отображение" => "Display",
        "Закреплённые" => "Pinned",
        "Оформление" => "Appearance",
        "Приложение" => "Application",
        "Сортировка" => "Sorting",
        "Вкладки" => "Tabs",
        "Видео" => "Video",
        other => other,
    }
}

pub fn english_label(id: &str, fallback: &'static str) -> &'static str {
    match id {
        "rename" => "Rename…",
        "toggle_pin" => "Pin / unpin",
        "tag_menu" => "Tags · filter and assign",
        "video_pause" => "Pause / Resume video",
        "capture_video_frame" => "Extract current frame",
        "extract_video_audio" => "Extract audio",
        "pinned_move_up" => "Move pinned item earlier",
        "pinned_move_down" => "Move pinned item later",
        "select_all" => "Select all",
        "use_as_video_background" => "Use as video background",
        "use_as_video_desktop_wallpaper" => "Send to Wallpaper Engine",
        "use_as_video_desktop_wallpaper_silent" => "Send to Wallpaper Engine without sound",
        "restart" => "Restart Katran",
        "transfer_copy" => "Copy between shelf and Folder",
        "use_as_background" => "Use as background",
        "use_as_desktop_wallpaper" => "Use as desktop wallpaper",
        "quit" => "Quit Katran",
        "paste_previous" => "Paste into previous window",
        "transfer_selection" => "Move between shelf and Folder",
        "add_to_katran" => "Add to Katran",
        "all" => "Folder tab",
        "folder_standard" => "Standard folders",
        "images" => "Images tab",
        "screenshots" => "Screenshots tab",
        "downloads" => "Downloads tab",
        "text" => "Text tab",
        "links" => "Links tab",
        "tables" => "Tables tab",
        "pods" => "Pods tab",
        "files" => "Files tab",
        "desktop" => "Desktop tab",
        "translate" => "Translate tab",
        "pages" => "Pages tab",
        "create_image_collection" => "Pack / unpack BULL",
        "create_bs_collection" => "Pack / unpack BS",
        "collection_fullscreen" => "Toggle collection fullscreen",
        "search_image_google_lens" => "Search image with Google Lens",
        "translate_image_ja" => "Translate image from Japanese",
        "translate_image_zh" => "Translate image from Simplified Chinese",
        "translate_image_zh_hant" => "Translate image from Traditional Chinese",
        "translate_image_ko" => "Translate image from Korean",
        "sort_arrival" => "Sort by arrival",
        "sort_arrival_reverse" => "Sort by arrival · reverse",
        "sort_pinned" => "Pinned in custom order, then by arrival",
        "sort_tags" => "Sort by tag order, untagged last",
        "sort_extension" => "Sort by extension",
        "sort_extension_reverse" => "Sort by extension · reverse",
        "sort_modified" => "Sort by modified date",
        "sort_modified_reverse" => "Sort by modified date · reverse",
        "sort_shuffle" => "Shuffle",
        "sort_natural" => "Sort by natural name",
        "sort_natural_reverse" => "Sort by natural name · reverse",
        "sort_size" => "Sort by size",
        "sort_size_reverse" => "Sort by size · reverse",
        "sort_name" => "Sort by name",
        "sort_name_reverse" => "Sort by name · reverse",
        "sort_origin" => "Sort by source",
        "sort_origin_reverse" => "Sort by source · reverse",
        "copy_text" => "Copy text as one document",
        "reveal" => "Show in File Explorer",
        "open_with" => "Open with…",
        "tabs_settings" => "Tab settings",
        "cleanup" => "Retry cache cleanup",
        "refresh" => "Refresh contents",
        "quicklook" => "Preview with QuickLook",
        "open" => "Open selected item",
        "apply_text_draft" => "Apply Text draft",
        "show_text_vault" => "Open Text vault folder",
        "move_to_pages" => "Move to Pages",
        "open_pages_vault" => "Open Pages vault in Obsidian",
        "copy" => "Copy selection",
        "delete" => "Delete selected items…",
        "save" => "Save selected items to folder…",
        "density_more" => "Smaller cards",
        "density_less" => "Larger cards",
        "tab_previous" => "Previous tab",
        "tab_next" => "Next tab",
        "shelf_search" => "Search shelf",
        "search_with_ai" => "Search with AI",
        "search_history_back" => "Previous search query",
        "search_history_forward" => "Next search query",
        "preview" => "Open preview / return to shelf",
        "gallery" => "Gallery",
        "list" => "Stream",
        "details" => "Mini stream",
        "settings" => "Settings",
        "toggle_images" => "Enable / disable Images",
        "toggle_screenshots" => "Enable / disable Screenshots",
        "toggle_downloads" => "Enable / disable Downloads",
        "toggle_text" => "Enable / disable Text",
        "toggle_links" => "Enable / disable Links",
        "toggle_tables" => "Enable / disable Tables",
        "toggle_pods" => "Enable / disable Pods",
        "toggle_files" => "Enable / disable Files",
        _ => fallback,
    }
}
pub const DEFS: &[Definition] = &[
    Definition {
        id: "rename",
        label: "Переименовать…",
        default_binding: "Ctrl E",
        rebindable: false,
        group: "Файл",
        in_palette: true,
    },
    Definition {
        id: "toggle_pin",
        label: "Закрепить / открепить",
        default_binding: "",
        rebindable: false,
        group: "Файл",
        in_palette: true,
    },
    Definition {
        id: "tag_menu",
        label: "Теги · фильтр и назначение",
        default_binding: "",
        rebindable: false,
        group: "Файл",
        in_palette: true,
    },
    Definition {
        id: "collection_fullscreen",
        label: "Полноэкранный просмотр коллекции",
        default_binding: "F11",
        rebindable: true,
        group: "Отображение",
        in_palette: true,
    },
    Definition {
        id: "create_image_collection",
        label: "Собрать / разобрать BULL",
        default_binding: "",
        rebindable: true,
        group: "Выбранное",
        in_palette: true,
    },
    Definition {
        id: "search_image_google_lens",
        label: "Найти изображение в Google Lens",
        default_binding: "",
        rebindable: true,
        group: "Выбранное",
        in_palette: true,
    },
    Definition {
        id: "translate_image_zh",
        label: "Перевести изображение с упрощённого китайского",
        default_binding: "",
        rebindable: true,
        group: "AI Commands",
        in_palette: true,
    },
    Definition {
        id: "translate_image_zh_hant",
        label: "Перевести изображение с традиционного китайского",
        default_binding: "",
        rebindable: true,
        group: "AI Commands",
        in_palette: true,
    },
    Definition {
        id: "translate_image_ko",
        label: "Перевести изображение с корейского",
        default_binding: "",
        rebindable: true,
        group: "AI Commands",
        in_palette: true,
    },
    Definition {
        id: "translate_image_ja",
        label: "Перевести изображение с японского",
        default_binding: "",
        rebindable: true,
        group: "AI Commands",
        in_palette: true,
    },
    Definition {
        id: "upscale_remacri_x2",
        label: "Remacri ×2",
        default_binding: "",
        rebindable: true,
        group: "AI Commands",
        in_palette: true,
    },
    Definition {
        id: "upscale_remacri_x4",
        label: "Remacri ×4",
        default_binding: "",
        rebindable: true,
        group: "AI Commands",
        in_palette: true,
    },
    Definition {
        id: "upscale_realesrgan_x2",
        label: "Real-ESRGAN ×2",
        default_binding: "",
        rebindable: true,
        group: "AI Commands",
        in_palette: true,
    },
    Definition {
        id: "upscale_realesrgan_x4",
        label: "Real-ESRGAN ×4",
        default_binding: "",
        rebindable: true,
        group: "AI Commands",
        in_palette: true,
    },
    Definition {
        id: "extract_video_audio",
        label: "Извлечь аудио",
        default_binding: "",
        rebindable: true,
        group: "Видео",
        in_palette: true,
    },
    Definition {
        id: "video_pause",
        label: "Пауза / Продолжить видео",
        default_binding: "P",
        rebindable: true,
        group: "Видео",
        in_palette: true,
    },
    Definition {
        id: "capture_video_frame",
        label: "Извлечь текущий кадр",
        default_binding: "",
        rebindable: true,
        group: "Видео",
        in_palette: true,
    },
    Definition {
        id: "pinned_move_up",
        label: "Поднять закреплённый объект",
        default_binding: "Ctrl Alt ArrowUp",
        rebindable: true,
        group: "Закреплённые",
        in_palette: true,
    },
    Definition {
        id: "pinned_move_down",
        label: "Опустить закреплённый объект",
        default_binding: "Ctrl Alt ArrowDown",
        rebindable: true,
        group: "Закреплённые",
        in_palette: true,
    },
    Definition {
        id: "select_all",
        label: "Выделить всё",
        default_binding: "Ctrl A",
        rebindable: true,
        group: "Выделение",
        in_palette: true,
    },
    Definition {
        id: "use_as_video_desktop_wallpaper_silent",
        label: "Передать в Wallpaper Engine без звука",
        default_binding: "",
        rebindable: true,
        group: "Оформление",
        in_palette: true,
    },
    Definition {
        id: "use_as_video_desktop_wallpaper",
        label: "Передать в Wallpaper Engine",
        default_binding: "",
        rebindable: true,
        group: "Оформление",
        in_palette: true,
    },
    Definition {
        id: "use_as_video_background",
        label: "Сделать видеофоном",
        default_binding: "",
        rebindable: true,
        group: "Видео",
        in_palette: true,
    },
    Definition {
        id: "restart",
        label: "Перезапустить Katran",
        default_binding: "",
        rebindable: true,
        group: "Приложение",
        in_palette: true,
    },
    Definition {
        id: "transfer_copy",
        label: "Копировать между полкой и Folder",
        default_binding: "Ctrl Tab",
        rebindable: true,
        group: "Передача",
        in_palette: true,
    },
    Definition {
        id: "use_as_background",
        label: "Использовать как фон",
        default_binding: "",
        rebindable: true,
        group: "Изображение",
        in_palette: true,
    },
    Definition {
        id: "use_as_desktop_wallpaper",
        label: "Использовать как обои рабочего стола",
        default_binding: "",
        rebindable: true,
        group: "Оформление",
        in_palette: true,
    },
    Definition {
        id: "quit",
        label: "Выйти из Katran",
        default_binding: "",
        rebindable: true,
        group: "Приложение",
        in_palette: true,
    },
    Definition {
        id: "paste_previous",
        label: "Вставить в предыдущее окно",
        default_binding: "Enter",
        rebindable: true,
        group: "Передача",
        in_palette: true,
    },
    Definition {
        id: "pods",
        label: "Таб: Pods",
        default_binding: "",
        rebindable: true,
        group: "Вид",
        in_palette: false,
    },
    Definition {
        id: "files",
        label: "Таб: Files",
        default_binding: "",
        rebindable: true,
        group: "Вид",
        in_palette: false,
    },
    Definition {
        id: "desktop",
        label: "Таб: Desktop",
        default_binding: "",
        rebindable: true,
        group: "Вид",
        in_palette: false,
    },
    Definition {
        id: "toggle_pods",
        label: "Включить / отключить Pods",
        default_binding: "",
        rebindable: true,
        group: "Вкладки",
        in_palette: false,
    },
    Definition {
        id: "transfer_selection",
        label: "Перенести между полкой и Folder",
        default_binding: "Shift Tab",
        rebindable: true,
        group: "Передача",
        in_palette: true,
    },
    Definition {
        id: "pages",
        label: "Вкладка Pages",
        default_binding: "",
        rebindable: true,
        group: "Навигация",
        in_palette: false,
    },
    Definition {
        id: "translate",
        label: "Таб: Translate",
        default_binding: "",
        rebindable: true,
        group: "Навигация",
        in_palette: true,
    },
    Definition {
        id: "add_to_katran",
        label: "Добавить в Катран",
        default_binding: "Ctrl Shift C",
        rebindable: true,
        group: "Передача",
        in_palette: true,
    },
    Definition {
        id: "tables",
        label: "Таб: Tables",
        default_binding: "",
        rebindable: true,
        group: "Вид",
        in_palette: false,
    },
    Definition {
        id: "toggle_tables",
        label: "Включить / отключить Tables",
        default_binding: "",
        rebindable: true,
        group: "Вкладки",
        in_palette: false,
    },
    Definition {
        id: "sort_arrival",
        label: "Сортировать по поступлению",
        default_binding: "",
        rebindable: true,
        group: "Сортировка",
        in_palette: true,
    },
    Definition {
        id: "sort_arrival_reverse",
        label: "Сортировать по поступлению · обратно",
        default_binding: "",
        rebindable: true,
        group: "Сортировка",
        in_palette: true,
    },
    Definition {
        id: "sort_pinned",
        label: "Закреплённые по своему порядку, затем по поступлению",
        default_binding: "",
        rebindable: true,
        group: "Сортировка",
        in_palette: true,
    },
    Definition {
        id: "sort_tags",
        label: "Сортировать по порядку тегов",
        default_binding: "",
        rebindable: true,
        group: "Сортировка",
        in_palette: true,
    },
    Definition {
        id: "sort_extension",
        label: "Сортировать по расширению",
        default_binding: "",
        rebindable: true,
        group: "Сортировка",
        in_palette: true,
    },
    Definition {
        id: "sort_extension_reverse",
        label: "Сортировать по расширению · обратно",
        default_binding: "",
        rebindable: true,
        group: "Сортировка",
        in_palette: true,
    },
    Definition {
        id: "sort_modified",
        label: "Сортировать по дате изменения",
        default_binding: "",
        rebindable: true,
        group: "Сортировка",
        in_palette: true,
    },
    Definition {
        id: "sort_modified_reverse",
        label: "Сортировать по дате изменения · обратно",
        default_binding: "",
        rebindable: true,
        group: "Сортировка",
        in_palette: true,
    },
    Definition {
        id: "sort_shuffle",
        label: "Перемешать",
        default_binding: "",
        rebindable: true,
        group: "Сортировка",
        in_palette: true,
    },
    Definition {
        id: "sort_natural",
        label: "Сортировать по естественному имени",
        default_binding: "",
        rebindable: true,
        group: "Сортировка",
        in_palette: true,
    },
    Definition {
        id: "sort_natural_reverse",
        label: "Сортировать по естественному имени · обратно",
        default_binding: "",
        rebindable: true,
        group: "Сортировка",
        in_palette: true,
    },
    Definition {
        id: "sort_size",
        label: "Сортировать по размеру",
        default_binding: "",
        rebindable: true,
        group: "Сортировка",
        in_palette: true,
    },
    Definition {
        id: "sort_size_reverse",
        label: "Сортировать по размеру · обратно",
        default_binding: "",
        rebindable: true,
        group: "Сортировка",
        in_palette: true,
    },
    Definition {
        id: "sort_name",
        label: "Сортировать по имени",
        default_binding: "",
        rebindable: true,
        group: "Сортировка",
        in_palette: true,
    },
    Definition {
        id: "sort_name_reverse",
        label: "Сортировать по имени · обратно",
        default_binding: "",
        rebindable: true,
        group: "Сортировка",
        in_palette: true,
    },
    Definition {
        id: "sort_origin",
        label: "Сортировать по источнику",
        default_binding: "",
        rebindable: true,
        group: "Сортировка",
        in_palette: true,
    },
    Definition {
        id: "sort_origin_reverse",
        label: "Сортировать по источнику · обратно",
        default_binding: "",
        rebindable: true,
        group: "Сортировка",
        in_palette: true,
    },
    Definition {
        id: "text",
        label: "Таб: Text",
        default_binding: "",
        rebindable: true,
        group: "Вид",
        in_palette: false,
    },
    Definition {
        id: "toggle_text",
        label: "Включить / отключить Text",
        default_binding: "",
        rebindable: true,
        group: "Вкладки",
        in_palette: false,
    },
    Definition {
        id: "links",
        label: "Открыть Links",
        default_binding: "",
        rebindable: true,
        group: "Вкладки",
        in_palette: false,
    },
    Definition {
        id: "toggle_links",
        label: "Включить / отключить Links",
        default_binding: "",
        rebindable: true,
        group: "Вкладки",
        in_palette: false,
    },
    Definition {
        id: "copy_text",
        label: "Копировать тексты одним текстом",
        default_binding: "",
        rebindable: true,
        group: "Файл",
        in_palette: true,
    },
    Definition {
        id: "reveal",
        label: "Показать в Проводнике",
        default_binding: "Ctrl Enter",
        rebindable: true,
        group: "Файл",
        in_palette: true,
    },
    Definition {
        id: "open_with",
        label: "Открыть с помощью…",
        default_binding: "Ctrl Shift Enter",
        rebindable: true,
        group: "Файл",
        in_palette: true,
    },
    Definition {
        id: "tabs_settings",
        label: "Настройки вкладок",
        default_binding: "",
        rebindable: true,
        group: "Приложение",
        in_palette: true,
    },
    Definition {
        id: "toggle_images",
        label: "Включить / отключить Images",
        default_binding: "",
        rebindable: true,
        group: "Вкладки",
        in_palette: false,
    },
    Definition {
        id: "toggle_screenshots",
        label: "Включить / отключить Screenshots",
        default_binding: "",
        rebindable: true,
        group: "Вкладки",
        in_palette: false,
    },
    Definition {
        id: "toggle_downloads",
        label: "Включить / отключить Downloads",
        default_binding: "",
        rebindable: true,
        group: "Вкладки",
        in_palette: false,
    },
    Definition {
        id: "cleanup",
        label: "Повторить очистку кэша",
        default_binding: "",
        rebindable: true,
        group: "Полка",
        in_palette: true,
    },
    Definition {
        id: "capture",
        label: "Приостановить / включить захват",
        default_binding: "",
        rebindable: true,
        group: "Полка",
        in_palette: true,
    },
    Definition {
        id: "refresh",
        label: "Обновить",
        default_binding: "F5",
        rebindable: true,
        group: "Полка",
        in_palette: true,
    },
    Definition {
        id: "quicklook",
        label: "Открыть через QuickLook",
        default_binding: "",
        rebindable: true,
        group: "Файл",
        in_palette: true,
    },
    Definition {
        id: "open",
        label: "Открыть приложением по умолчанию",
        default_binding: "Alt Enter",
        rebindable: true,
        group: "Файл",
        in_palette: true,
    },
    Definition {
        id: "apply_text_draft",
        label: "Применить правки текста",
        default_binding: "",
        rebindable: true,
        group: "Файл",
        in_palette: true,
    },
    Definition {
        id: "move_to_pages",
        label: "Перенести в Pages",
        default_binding: "",
        rebindable: true,
        group: "Файл",
        in_palette: true,
    },
    Definition {
        id: "open_pages_vault",
        label: "Открыть Pages в Obsidian",
        default_binding: "",
        rebindable: true,
        group: "Файл",
        in_palette: true,
    },
    Definition {
        id: "show_text_vault",
        label: "Открыть папку Text vault",
        default_binding: "",
        rebindable: true,
        group: "Файл",
        in_palette: true,
    },
    Definition {
        id: "copy",
        label: "Копировать выбранное",
        default_binding: "Ctrl C",
        rebindable: true,
        group: "Файл",
        in_palette: true,
    },
    Definition {
        id: "delete",
        label: "Убрать с полки",
        default_binding: "Delete",
        rebindable: true,
        group: "Файл",
        in_palette: true,
    },
    Definition {
        id: "save",
        label: "Сохранить выбранное в папку…",
        default_binding: "",
        rebindable: true,
        group: "Файл",
        in_palette: true,
    },
    Definition {
        id: "density_more",
        label: "Больше карточек",
        default_binding: "Ctrl Minus",
        rebindable: true,
        group: "Вид",
        in_palette: true,
    },
    Definition {
        id: "density_less",
        label: "Крупнее карточки",
        default_binding: "Ctrl Plus / Ctrl Equals / Ctrl Shift Plus / Ctrl Shift Equals",
        rebindable: true,
        group: "Вид",
        in_palette: true,
    },
    Definition {
        id: "tab_position_1",
        label: "Tab position 1",
        default_binding: "1",
        rebindable: true,
        group: "Вид",
        in_palette: false,
    },
    Definition {
        id: "tab_position_2",
        label: "Tab position 2",
        default_binding: "2",
        rebindable: true,
        group: "Вид",
        in_palette: false,
    },
    Definition {
        id: "tab_position_3",
        label: "Tab position 3",
        default_binding: "3",
        rebindable: true,
        group: "Вид",
        in_palette: false,
    },
    Definition {
        id: "tab_position_4",
        label: "Tab position 4",
        default_binding: "4",
        rebindable: true,
        group: "Вид",
        in_palette: false,
    },
    Definition {
        id: "tab_position_5",
        label: "Tab position 5",
        default_binding: "5",
        rebindable: true,
        group: "Вид",
        in_palette: false,
    },
    Definition {
        id: "tab_position_6",
        label: "Tab position 6",
        default_binding: "6",
        rebindable: true,
        group: "Вид",
        in_palette: false,
    },
    Definition {
        id: "tab_position_7",
        label: "Tab position 7",
        default_binding: "7",
        rebindable: true,
        group: "Вид",
        in_palette: false,
    },
    Definition {
        id: "tab_position_8",
        label: "Tab position 8",
        default_binding: "8",
        rebindable: true,
        group: "Вид",
        in_palette: false,
    },
    Definition {
        id: "tab_position_9",
        label: "Tab position 9",
        default_binding: "9",
        rebindable: true,
        group: "Вид",
        in_palette: false,
    },
    Definition {
        id: "downloads",
        label: "Downloads",
        default_binding: "",
        rebindable: true,
        group: "Вид",
        in_palette: false,
    },
    Definition {
        id: "tab_previous",
        label: "Предыдущая категория",
        default_binding: "Ctrl Shift ArrowLeft",
        rebindable: true,
        group: "Вид",
        in_palette: false,
    },
    Definition {
        id: "tab_next",
        label: "Следующая категория",
        default_binding: "Ctrl Shift ArrowRight",
        rebindable: true,
        group: "Вид",
        in_palette: false,
    },
    Definition {
        id: "tab_toggle",
        label: "All / предыдущий таб",
        default_binding: "Tab",
        rebindable: false,
        group: "Вид",
        in_palette: true,
    },
    Definition {
        id: "toggle_pinned_view",
        label: "Все / закреплённые в категории",
        default_binding: "Period",
        rebindable: true,
        group: "Вид",
        in_palette: true,
    },
    Definition {
        id: "folder_favorites",
        label: "Избранные папки",
        default_binding: "Ctrl F",
        rebindable: true,
        group: "Folder",
        in_palette: false,
    },
    Definition {
        id: "folder_history",
        label: "История папок",
        default_binding: "Ctrl H",
        rebindable: true,
        group: "Folder",
        in_palette: false,
    },
    Definition {
        id: "folder_standard",
        label: "Стандартные папки",
        default_binding: "Ctrl Y",
        rebindable: true,
        group: "Folder",
        in_palette: false,
    },
    Definition {
        id: "shelf_search",
        label: "Поиск на полке",
        default_binding: "Ctrl T",
        rebindable: true,
        group: "Вид",
        in_palette: true,
    },
    Definition {
        id: "search_with_ai",
        label: "Поиск с ИИ",
        default_binding: "Ctrl Shift T",
        rebindable: true,
        group: "Вид",
        in_palette: false,
    },
    Definition {
        id: "search_history_back",
        label: "Предыдущий поисковый запрос",
        default_binding: "",
        rebindable: true,
        group: "Вид",
        in_palette: false,
    },
    Definition {
        id: "search_history_forward",
        label: "Следующий поисковый запрос",
        default_binding: "",
        rebindable: true,
        group: "Вид",
        in_palette: false,
    },
    Definition {
        id: "all",
        label: "Таб: Folder",
        default_binding: "",
        rebindable: true,
        group: "Вид",
        in_palette: false,
    },
    Definition {
        id: "images",
        label: "Таб: Images",
        default_binding: "",
        rebindable: true,
        group: "Вид",
        in_palette: false,
    },
    Definition {
        id: "screenshots",
        label: "Таб: Screenshots",
        default_binding: "",
        rebindable: true,
        group: "Вид",
        in_palette: false,
    },
    Definition {
        id: "preview",
        label: "Просмотр / полка",
        default_binding: "Space",
        rebindable: true,
        group: "Вид",
        in_palette: true,
    },
    Definition {
        id: "gallery",
        label: "Вид: галерея",
        default_binding: "",
        rebindable: true,
        group: "Вид",
        in_palette: true,
    },
    Definition {
        id: "list",
        label: "Вид: поток",
        default_binding: "",
        rebindable: true,
        group: "Вид",
        in_palette: true,
    },
    Definition {
        id: "details",
        label: "Вид: мини-поток",
        default_binding: "",
        rebindable: true,
        group: "Вид",
        in_palette: true,
    },
    Definition {
        id: "settings",
        label: "Настройки",
        default_binding: "Ctrl Comma",
        rebindable: true,
        group: "Приложение",
        in_palette: true,
    },
    Definition {
        id: "commands",
        label: "Actions",
        default_binding: "Ctrl K",
        rebindable: false,
        group: "Приложение",
        in_palette: false,
    },
];
// Keep the command payload indirect as preferences grow; intent-only actions stay small.
pub enum Dispatch {
    Command(Box<Command>),
    Intent(serde_json::Value),
}
fn command(value: Command) -> Dispatch {
    Dispatch::Command(Box::new(value))
}
pub fn upscale_operation(id: &str) -> Option<crate::UpscaleOperation> {
    use crate::UpscaleOperation::*;
    match id {
        "upscale_remacri_x2" => Some(RemacriX2),
        "upscale_remacri_x4" => Some(RemacriX4),
        "upscale_realesrgan_x2" => Some(RealEsrganX2),
        "upscale_realesrgan_x4" => Some(RealEsrganX4),
        _ => None,
    }
}
pub fn resolve(id: &str, state: &Interaction, capture: bool) -> Option<Dispatch> {
    if let Some(operation) = upscale_operation(id) {
        return Some(command(Command::UpscaleSelectedImage { operation }));
    }
    if let Some((mode, reverse)) = crate::sorting::action_sort(id) {
        return Some(command(Command::SetSort {
            mode,
            reverse,
            seed: None,
        }));
    }
    let selected = || {
        if state.selected.is_empty() {
            state.cursor.into_iter().collect()
        } else {
            state.selected.clone()
        }
    };
    if let Some(position) = id
        .strip_prefix("tab_position_")
        .and_then(|p| p.parse::<u8>().ok())
        .filter(|p| (1..=9).contains(p))
    {
        return Some(command(Command::SelectTabPosition { position }));
    }
    Some(match id {
        "pinned_move_up" | "pinned_move_down" => command(Command::MovePinned {
            id: state
                .selected
                .first()
                .copied()
                .or(state.cursor)
                .unwrap_or(0),
            direction: if id == "pinned_move_up" {
                crate::pinned_order::Direction::Up
            } else {
                crate::pinned_order::Direction::Down
            },
        }),
        "collection_fullscreen" => {
            Dispatch::Intent(serde_json::json!({"intent":"toggle_collection_fullscreen"}))
        }
        "toggle_pinned_view" => command(Command::TogglePinnedView),
        "shelf_search" => Dispatch::Intent(serde_json::json!({"intent":"toggle_shelf_search"})),
        "search_history_back" | "search_history_forward" => {
            Dispatch::Intent(serde_json::json!({"intent":id}))
        }
        "folder_favorites" if state.tab == crate::interaction::ShelfTab::All => {
            Dispatch::Intent(serde_json::json!({"intent":"folder_favorites"}))
        }
        "folder_history" if state.tab == crate::interaction::ShelfTab::All => {
            Dispatch::Intent(serde_json::json!({"intent":"folder_history"}))
        }
        "folder_standard" if state.tab == crate::interaction::ShelfTab::All => {
            Dispatch::Intent(serde_json::json!({"intent":"folder_standard"}))
        }
        "search_with_ai" => Dispatch::Intent(serde_json::json!({"intent":"search_with_ai"})),
        "files" => command(Command::SetTab {
            tab: crate::interaction::ShelfTab::Files,
        }),
        "desktop" => command(Command::SetTab {
            tab: crate::interaction::ShelfTab::Desktop,
        }),
        "pages" => command(Command::SetTab {
            tab: crate::interaction::ShelfTab::Pages,
        }),
        "translate" => command(Command::SetTab {
            tab: crate::interaction::ShelfTab::Translate,
        }),
        "translate_image_ja" => command(Command::TranslateSelectedImage),
        "translate_image_zh" => command(Command::TranslateSelectedImageFrom {
            source: crate::api::ImageTranslationSource::Chinese,
        }),
        "translate_image_zh_hant" => command(Command::TranslateSelectedImageFrom {
            source: crate::api::ImageTranslationSource::TraditionalChinese,
        }),
        "translate_image_ko" => command(Command::TranslateSelectedImageFrom {
            source: crate::api::ImageTranslationSource::Korean,
        }),
        "select_all" => command(Command::SelectAll),
        "transfer_selection" => command(Command::TransferSelection),
        "add_to_katran" => command(Command::AddFolderFiles { ids: selected() }),
        "tables" => command(Command::SetTab {
            tab: crate::interaction::ShelfTab::Tables,
        }),
        "toggle_tables" => command(Command::ToggleTabEnabled {
            tab: crate::interaction::ShelfTab::Tables,
        }),
        "links" => command(Command::SetTab {
            tab: crate::interaction::ShelfTab::Links,
        }),
        "toggle_links" => command(Command::ToggleTabEnabled {
            tab: crate::interaction::ShelfTab::Links,
        }),
        "text" => command(Command::SetTab {
            tab: crate::interaction::ShelfTab::Text,
        }),
        "toggle_text" => command(Command::ToggleTabEnabled {
            tab: crate::interaction::ShelfTab::Text,
        }),
        "copy_text" => command(Command::CopySelectedText),
        "quicklook" => command(Command::PreviewExternal {
            id: state
                .cursor
                .or_else(|| state.selected.first().copied())
                .unwrap_or(0),
        }),
        "density_more" => command(Command::AdjustDensity { delta: 1 }),
        "density_less" => command(Command::AdjustDensity { delta: -1 }),
        "tab_toggle" => command(Command::ToggleTab),
        "pods" => command(Command::SetTab {
            tab: crate::interaction::ShelfTab::Pods,
        }),
        "toggle_pods" => command(Command::ToggleTabEnabled {
            tab: crate::interaction::ShelfTab::Pods,
        }),
        "paste_previous" => Dispatch::Intent(serde_json::json!({"paste_previous":true})),
        "restart" => command(Command::RestartApplication),
        "quit" => Dispatch::Intent(serde_json::json!({"quit":true})),
        "tab_previous" => command(Command::NavigateTab { delta: -1 }),
        "tab_next" => command(Command::NavigateTab { delta: 1 }),
        "all" => command(Command::SetTab {
            tab: crate::interaction::ShelfTab::All,
        }),
        "images" => command(Command::SetTab {
            tab: crate::interaction::ShelfTab::Images,
        }),
        "downloads" => command(Command::SetTab {
            tab: crate::interaction::ShelfTab::Downloads,
        }),
        "screenshots" => command(Command::SetTab {
            tab: crate::interaction::ShelfTab::Screenshots,
        }),
        "preview" => command(Command::TogglePreview),
        "rename" => Dispatch::Intent(serde_json::json!({"intent":"rename"})),
        "toggle_pin" => Dispatch::Intent(serde_json::json!({"intent":"toggle_pin"})),
        "tag_menu" => Dispatch::Intent(serde_json::json!({"intent":"tag_menu"})),
        "cleanup" => command(Command::MaintainCache),
        "open_with" => command(Command::ListOpenApps {
            id: state
                .cursor
                .or_else(|| state.selected.first().copied())
                .unwrap_or(0),
        }),
        "apply_text_draft" => command(Command::ApplyTextDraft {
            id: state
                .cursor
                .or_else(|| state.selected.first().copied())
                .unwrap_or(0),
        }),
        "show_text_vault" => command(Command::ShowTextVault),
        "move_to_pages" => command(Command::MoveToPages),
        "open_pages_vault" => command(Command::OpenPagesVault),
        "open" | "reveal" => command(Command::OpenFile {
            id: state
                .cursor
                .or_else(|| state.selected.first().copied())
                .unwrap_or(0),
            operation: match id {
                "reveal" => crate::open_file::Operation::Reveal,
                "open_with" => crate::open_file::Operation::OpenWith,
                _ => crate::open_file::Operation::Open,
            },
        }),
        "tabs_settings" => command(Command::ShowTabSettings),
        "toggle_images" => command(Command::ToggleTabEnabled {
            tab: crate::interaction::ShelfTab::Images,
        }),
        "toggle_screenshots" => command(Command::ToggleTabEnabled {
            tab: crate::interaction::ShelfTab::Screenshots,
        }),
        "toggle_downloads" => command(Command::ToggleTabEnabled {
            tab: crate::interaction::ShelfTab::Downloads,
        }),
        "copy" => command(Command::CopySelectionAction),
        "delete" => command(Command::DeleteSelection {
            ids: selected(),
            confirmed: false,
        }),
        "save" => {
            Dispatch::Intent(serde_json::json!({"intent":"choose_destination","ids":selected()}))
        }
        "gallery" => command(Command::SetView {
            view: View::Gallery,
        }),
        "list" => command(Command::SetView { view: View::List }),
        "details" => command(Command::SetView {
            view: View::Details,
        }),
        "capture" => command(Command::SetCaptureEnabled { enabled: !capture }),
        "refresh" => command(Command::List { limit: 1000 }),
        "transfer_copy" => command(Command::CopySelection),
        "create_image_collection" => command(Command::CreateImageCollection),
        "create_bs_collection" => command(Command::CreateBsCollection),
        "search_image_google_lens" => command(Command::SearchSelectedImageWithGoogleLens),
        "use_as_background" => command(Command::UseSelectedImageAsBackground),
        "use_as_desktop_wallpaper" => command(Command::UseSelectedImageAsDesktopWallpaper),
        "extract_video_audio" => {
            Dispatch::Intent(serde_json::json!({"intent":"extract_video_audio"}))
        }
        "video_pause" => command(Command::ToggleMediaPause { session: None }),
        "capture_video_frame" => command(Command::CaptureMediaFrame { session: None }),
        "use_as_video_background" => command(Command::UseSelectedVideoAsBackground),
        "use_as_video_desktop_wallpaper" => command(Command::UseSelectedVideoAsDesktopWallpaper),
        "use_as_video_desktop_wallpaper_silent" => {
            command(Command::UseSelectedVideoAsSilentDesktopWallpaper)
        }
        "settings" => command(Command::ShowSettings),
        "commands" => Dispatch::Intent(serde_json::json!({"intent":"show_commands"})),
        _ => return None,
    })
}

#[cfg(test)]
mod collection_fullscreen_tests {
    use super::*;
    #[test]
    fn fullscreen_action_resolves_to_ui_intent_and_uses_f11() {
        let definition = DEFS
            .iter()
            .find(|d| d.id == "collection_fullscreen")
            .unwrap();
        assert_eq!(definition.default_binding, "F11");
        assert!(definition.rebindable && definition.in_palette);
        assert_eq!(crate::shortcuts::normalize("F11").unwrap(), "F11");
        match resolve("collection_fullscreen", &Interaction::default(), false) {
            Some(Dispatch::Intent(value)) => {
                assert_eq!(value["intent"], "toggle_collection_fullscreen")
            }
            _ => panic!("expected collection fullscreen intent"),
        }
    }
}
