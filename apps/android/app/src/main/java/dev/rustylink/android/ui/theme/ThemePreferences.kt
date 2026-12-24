package dev.rustylink.android.ui.theme

import android.content.Context
import android.content.SharedPreferences

enum class AppThemeMode {
    SYSTEM,
    LIGHT,
    DARK,
}

/**
 * Persistent UI preferences stored in `rustylink_ui_prefs`.
 */
class ThemePreferences(context: Context) {
    private val prefs: SharedPreferences =
        context.getSharedPreferences(PREFS_NAME, Context.MODE_PRIVATE)

    var themeMode: AppThemeMode
        get() {
            val stored = prefs.getString(KEY_THEME_MODE, AppThemeMode.SYSTEM.name)
            return runCatching { AppThemeMode.valueOf(stored ?: AppThemeMode.SYSTEM.name) }
                .getOrDefault(AppThemeMode.SYSTEM)
        }
        set(value) {
            prefs.edit().putString(KEY_THEME_MODE, value.name).apply()
        }

    var reducedTransparency: Boolean
        get() = prefs.getBoolean(KEY_REDUCED_TRANSPARENCY, false)
        set(value) {
            prefs.edit().putBoolean(KEY_REDUCED_TRANSPARENCY, value).apply()
        }

    companion object {
        const val PREFS_NAME = "rustylink_ui_prefs"
        private const val KEY_THEME_MODE = "theme_mode"
        private const val KEY_REDUCED_TRANSPARENCY = "reduced_transparency"
    }
}
