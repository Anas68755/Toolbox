import data from "./i18n/translations.json";

const dicts: Record<string, Record<string, string>> = data.dicts;

/** Language code -> the language's name in itself ("ar" -> "العربية"). */
export const LANG_NAMES: Record<string, string> = data.langNames;
/** Language codes in the original app's order. */
export const LANG_CODES: string[] = Object.keys(data.langNames);
export const SECTIONS: string[] = data.sections;
const RTL_LANGS: string[] = data.rtl;

/**
 * Strings of the new shell that the original app did not have. English is the
 * key, exactly like the extracted dictionaries.
 */
const SHELL: Record<string, Record<string, string>> = {
  "Font size": { ar: "حجم الخط", zh: "字体大小", hi: "फ़ॉन्ट आकार", es: "Tamaño de letra", fr: "Taille de police", bn: "ফন্টের আকার", pt: "Tamanho da fonte", ru: "Размер шрифта", ur: "فونٹ کا سائز" },
  Small: { ar: "صغير", zh: "小", hi: "छोटा", es: "Pequeño", fr: "Petit", bn: "ছোট", pt: "Pequeno", ru: "Маленький", ur: "چھوٹا" },
  Normal: { ar: "عادي", zh: "标准", hi: "सामान्य", es: "Normal", fr: "Normal", bn: "সাধারণ", pt: "Normal", ru: "Обычный", ur: "عمومی" },
  Large: { ar: "كبير", zh: "大", hi: "बड़ा", es: "Grande", fr: "Grand", bn: "বড়", pt: "Grande", ru: "Большой", ur: "بڑا" },
  "Extra large": { ar: "كبير جدًا", zh: "特大", hi: "बहुत बड़ा", es: "Muy grande", fr: "Très grand", bn: "অনেক বড়", pt: "Muito grande", ru: "Очень большой", ur: "بہت بڑا" },
  CPU: { ar: "المعالج", zh: "处理器", hi: "प्रोसेसर", es: "Procesador", fr: "Processeur", bn: "প্রসেসর", pt: "Processador", ru: "Процессор", ur: "پروسیسر" },
  Memory: { ar: "الذاكرة", zh: "内存", hi: "मेमोरी", es: "Memoria", fr: "Mémoire", bn: "মেমোরি", pt: "Memória", ru: "Память", ur: "میموری" },
  Swap: { ar: "التبديل", zh: "交换空间", hi: "स्वैप", es: "Intercambio", fr: "Swap", bn: "সোয়াপ", pt: "Swap", ru: "Подкачка", ur: "سوئیم" },
  Disk: { ar: "القرص", zh: "磁盘", hi: "डिस्क", es: "Disco", fr: "Disque", bn: "ডিস্ক", pt: "Disco", ru: "Диск", ur: "ڈسک" },
  Uptime: { ar: "مدة التشغيل", zh: "运行时间", hi: "अपटाइम", es: "Tiempo encendido", fr: "Temps de fonctionnement", bn: "চালু সময়", pt: "Tempo ligado", ru: "Время работы", ur: "اپ ٹائم" },
  "Operating system": { ar: "نظام التشغيل", zh: "操作系统", hi: "ऑपरेटिंग सिस्टम", es: "Sistema operativo", fr: "Système", bn: "অপারেটিং সিস্টে\u0645", pt: "Sistema operacional", ru: "Операционная система", ur: "آپریٹنگ سسٹم" },
  Kernel: { ar: "النواة", zh: "内核", hi: "कर्नल", es: "Núcleo", fr: "Noyau", bn: "কার্নেল", pt: "Kernel", ru: "Ядро", ur: "کرنل" },
  "Data folder": { ar: "مجلد البيانات", zh: "数据文件夹", hi: "डेटा फ़ोल्डर", es: "Carpeta de datos", fr: "Dossier de données", bn: "डेटা ফোল্ডার", pt: "Pasta de dados", ru: "Папка данных", ur: "ڈیٹا فولڈر" },
  "Portable mode": { ar: "الوضع المحمول", zh: "便携模式", hi: "पोर्टेबल मोड", es: "Modo portable", fr: "Mode portable", bn: "পोর्टेबল মোড", pt: "Modo portátil", ru: "Портативный режим", ur: "پورٹیبل موڈ" },
  Version: { ar: "الإصدار", zh: "版本", hi: "संस्करण", es: "Versión", fr: "Version", bn: "সংস্করণ", pt: "Versão", ru: "Версия", ur: "ورژن" },
  Privacy: { ar: "الخصوصية", zh: "隐私", hi: "गोपनीयता", es: "Privacidad", fr: "Confidentialité", bn: "গোপনীয়তা", pt: "Privacidade", ru: "Конфиденциальность", ur: "رازداری" },
  "Browser preview": { ar: "معاينة في المتصفح", zh: "浏览器预览", hi: "ब्राउज़र पूर्वावलोकन", es: "Vista previa en el navegador", fr: "Aperçu dans le navigateur", bn: "ব্রাউজার প্রিভিউ", pt: "Prévia no navegador", ru: "Предпросмотр в браузере", ur: "براؤزر پیش نظار" },
  "Values are simulated": { ar: "القيم محاكاة", zh: "数据为模拟值", hi: "मान नकली हैं", es: "Los valores son simulados", fr: "Valeurs simulées", bn: "মানগুলি অনুকরণ করা", pt: "Valores simulados", ru: "Значения имитируются", ur: "اقدار نقل شدہ ہیں" },
  "Not available yet": { ar: "غير متاح بعد", zh: "尚未推出", hi: "अभी उपलब्ध नहीं", es: "Aún no disponible", fr: "Pas encore disponible", bn: "এখনও উপলব্ধ নয়", pt: "Ainda não disponível", ru: "Пока недоступно", ur: "ابھی دستیاب نہیں" },
  "Coming in step {n}": { ar: "سيصل في الخطوة {n}", zh: "将在第 {n} 步推出", hi: "चरण {n} में आ रहा है", es: "Llegará en el paso {n}", fr: "Disponible à l'étape {n}", bn: "ধাপ {n}-এ আসছে", pt: "Chega na etapa {n}", ru: "Появится на шаге {n}", ur: "مرحلہ {n} میں آئے گا" },
  "Confirm reset": { ar: "تأكيد إعادة الضبط", zh: "确认重置", hi: "रीसेट की पुष्टि करें", es: "Confirmar restablecimiento", fr: "Confirmer la réinitialisation", bn: "রিসেট নিশ্চিত করুন", pt: "Confirmar redefinição", ru: "Подтвердить сброс", ur: "ری سیٹ کی تصدیق کریں" },
  "Step {n}: {title}": { ar: "الخطوة {n}: {title}", zh: "第 {n} 步：{title}", hi: "चरण {n}: {title}", es: "Paso {n}: {title}", fr: "Étape {n} : {title}", bn: "ধাপ {n}: {title}", pt: "Etapa {n}: {title}", ru: "Шаг {n}: {title}", ur: "مرحلہ {n}: {title}" },
  Cancel: { ar: "إلغاء", zh: "取消", hi: "रद्द करें", es: "Cancelar", fr: "Annuler", bn: "বাতিল", pt: "Cancelar", ru: "Отмена", ur: "منسوخ" },
  "About text 1": { ar: "حقيبة أدوات لسطح المكتب تضم {n} أداة في 11 قسمًا. يعمل كل شيء على جهازك.", zh: "一款桌面工具箱，包含 {n} 个工具、11 个分类。所有内容都在你的设备上运行。", hi: "एक डेस्कटॉप टूलकिट जिसमें 11 श्रेणियों में {n} उपकरण हैं। सब कुछ आपके ही डिवाइस पर चलता है।", es: "Una caja de herramientas de escritorio con {n} herramientas en 11 categorías. Todo se ejecuta en tu propio dispositivo.", fr: "Une boîte à outils de bureau avec {n} outils répartis en 11 catégories. Tout fonctionne sur votre propre appareil.", bn: "১১টি বিভাগে {n}টি সরঞ্জাম সহ একটি ডেস্কটপ টুলকিট। সবকিছু আপনার নিজের ডিভাইসে চলে।", pt: "Uma caixa de ferramentas de desktop com {n} ferramentas em 11 categorias. Tudo roda no seu próprio dispositivo.", ru: "Настольный набор из {n} инструментов в 11 категориях. Всё работает на вашем устройстве.", ur: "ایک ڈیسک ٹاپ ٹول باکس جس میں 11 زمرہ جات میں {n} اوزار ہیں۔ سب کچھ آپ کے اپنے آلے پر چلتا ہے۔" },
  "About text 2": { ar: "لا تخزين سحابي ولا تتبع ولا تحليلات ولا قياس عن بُعد. لا يُستخدم الإنترنت إلا عندما تشغّل أداة من قسم الخدمات.", zh: "没有云存储、没有跟踪、没有分析、没有遥测。只有当你使用 API 工具时才会联网。", hi: "कोई क्लाउड स्टोरेज, कोई ट्रैकिंग, कोई एनालिटिक्स और कोई टेलीमेट्री नहीं। नेटवर्क का उपयोग केवल तब होता है जब आप कोई API उपकरण चालू करते हैं।", es: "Sin nube, sin rastreo, sin analíticas y sin telemetría. La red solo se usa cuando inicias una herramienta de API.", fr: "Pas de cloud, pas de suivi, pas d'analyse et pas de télémétrie. Le réseau n'est utilisé que lorsque vous lancez un outil d'API.", bn: "কোনো ক্লাউড স্টোরেজ, ট্র্যাকিং, অ্যানালিটিক্স বা টেলিমেট্রি নেই। শুধুমাত্র কোনো API সরঞ্জাম চালু করলে নেটওয়ার্ক ব্যবহৃত হয়।", pt: "Sem nuvem, sem rastreamento, sem análises e sem telemetria. A rede só é usada quando você inicia uma ferramenta de API.", ru: "Без облака, без отслеживания, без аналитики и телеметрии. Сеть используется только когда вы запускаете инструмент из раздела API.", ur: "نہ کلاؤڈ اسٹوریج، نہ ٹریکنگ، نہ اینالیٹکس اور نہ ٹیلیمٹری۔ نیٹ ورک صرف تب استعمال ہوتا ہے جب آپ کوئی API اوزار شروع کریں۔" },
  "About text 3": { ar: "نافذة التطبيق مبنية بـ Tauri وتعمل الأدوات بلغة Rust؛ تبقى إعداداتك وملفاتك في مجلد البيانات.", zh: "窗口由 Tauri 构建，工具由 Rust 实现；你的设置和文件保存在数据文件夹中。", hi: "विंडो Tauri से बनी है और उपकरण Rust में चलते हैं; आपकी सेटिंग्स और फ़ाइलें डेटा फ़ोल्डर में रहती हैं।", es: "La ventana está construida con Tauri y las herramientas se ejecutan en Rust; tus ajustes y archivos permanecen en la carpeta de datos.", fr: "La fenêtre est construite avec Tauri et les outils s'exécutent en Rust ; vos réglages et fichiers restent dans le dossier de données.", bn: "উইন্ডোটি Tauri দিয়ে তৈরি এবং সরঞ্জামগুলো Rust-এ চলে; আপনার সেটিংস ও ফাইল ডেটা ফোল্ডারে থাকে।", pt: "A janela é construída com Tauri e as ferramentas rodam em Rust; seus ajustes e arquivos ficam na pasta de dados.", ru: "Окно построено на Tauri, инструменты работают на Rust; настройки и файлы остаются в папке данных.", ur: "ونڈو Tauri سے بنی ہے اور اوزار Rust میں چلتے ہیں؛ آپ کی ترتیبات اور فائلیں ڈیٹا فولڈر میں رہتی ہیں۔" },
};

let current = "en";

/** Switch the UI language and the text direction. */
export function setLanguage(lang: string): void {
  current = LANG_NAMES[lang] ? lang : "en";
  document.documentElement.lang = current;
  document.documentElement.dir = RTL_LANGS.includes(current) ? "rtl" : "ltr";
}

export function currentLanguage(): string {
  return current;
}

/** Translate an English UI string; unknown strings are returned unchanged. */
export function t(key: string): string {
  return dicts[current]?.[key] ?? SHELL[key]?.[current] ?? key;
}

/** Translate and fill `{name}` placeholders. */
export function tf(key: string, values: Record<string, string | number>): string {
  return t(key).replace(/\{(\w+)\}/g, (match, name: string) =>
    name in values ? String(values[name]) : match,
  );
}

export function isMac(): boolean {
  return /Mac|iPhone|iPad/.test(navigator.platform);
}

export function modKey(): string {
  return isMac() ? "⌘" : "Ctrl";
}
