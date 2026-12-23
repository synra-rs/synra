package com.synra.app

import android.app.Activity
import android.content.Context
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.core.content.edit
import androidx.core.view.WindowCompat

internal enum class Appearance(val label: String) {
    Dark("深色"), Light("浅色"), System("跟随系统")
}

// Match the semantic roles of crates/ui/src/palette.rs, including native dialogs.
private fun scheme(dark: Boolean): ColorScheme {
    fun tone(night: Long, day: Long) = Color(if (dark) night else day)
    val screen = tone(0xFF121018, 0xFFF5F4F8)
    val surface = tone(0xFF1C1825, 0xFFFFFFFF)
    val raised = tone(0xFF272233, 0xFFEDEAF3)
    val ink = tone(0xFFF3EEF8, 0xFF211B2D)
    val selected = tone(0xFF36284F, 0xFFE9E1FA)
    val lilac = tone(0xFFC7B7FF, 0xFF5136AB)
    val base = if (dark) darkColorScheme() else lightColorScheme()
    return base.copy(
        background = screen,
        onBackground = ink,
        surface = surface,
        onSurface = ink,
        surfaceVariant = raised,
        surfaceContainer = surface,
        surfaceContainerHigh = surface,
        surfaceContainerHighest = raised,
        onSurfaceVariant = tone(0xFFBCB3CA, 0xFF5E576B),
        outline = tone(0xFF827894, 0xFF797284),
        outlineVariant = tone(0xFF40394E, 0xFFDAD6E1),
        primary = tone(0xFFB8A5FF, 0xFF5E43C4),
        onPrimary = tone(0xFF21133A, 0xFFFFFFFF),
        primaryContainer = selected,
        onPrimaryContainer = lilac,
        secondaryContainer = selected,
        onSecondaryContainer = lilac,
        error = tone(0xFFFF9AA7, 0xFFA12B3E),
    )
}

private val typography = Typography(
    headlineSmall = TextStyle(fontSize = 27.sp, lineHeight = 36.sp, fontWeight = FontWeight.Bold),
    titleLarge = TextStyle(fontSize = 19.sp, lineHeight = 26.sp, fontWeight = FontWeight.SemiBold),
    titleMedium = TextStyle(fontSize = 17.sp, lineHeight = 24.sp, fontWeight = FontWeight.SemiBold),
    bodyLarge = TextStyle(fontSize = 15.sp, lineHeight = 23.sp),
    bodyMedium = TextStyle(fontSize = 14.sp, lineHeight = 21.sp),
    bodySmall = TextStyle(fontSize = 13.sp, lineHeight = 19.sp),
    labelLarge = TextStyle(fontSize = 14.sp, lineHeight = 20.sp, fontWeight = FontWeight.SemiBold),
)

@Composable
internal fun SynraTheme(content: @Composable (Appearance, (Appearance) -> Unit) -> Unit) {
    val context = LocalContext.current
    val prefs = remember(context) { context.getSharedPreferences("appearance", Context.MODE_PRIVATE) }
    var appearance by remember(prefs) {
        val saved = prefs.getString("theme", null)
        mutableStateOf(Appearance.entries.find { it.name == saved } ?: Appearance.Dark)
    }
    val dark = when (appearance) {
        Appearance.Dark -> true
        Appearance.Light -> false
        Appearance.System -> isSystemInDarkTheme()
    }
    val view = LocalView.current
    LaunchedEffect(view, dark) {
        val window = (context as? Activity)?.window ?: return@LaunchedEffect
        WindowCompat.getInsetsController(window, view).apply {
            isAppearanceLightStatusBars = !dark
            isAppearanceLightNavigationBars = !dark
        }
    }
    MaterialTheme(
        colorScheme = remember(dark) { scheme(dark) },
        typography = typography,
        shapes = Shapes(
            extraSmall = RoundedCornerShape(8.dp),
            small = RoundedCornerShape(8.dp),
            medium = RoundedCornerShape(14.dp),
            large = RoundedCornerShape(14.dp),
            extraLarge = RoundedCornerShape(16.dp),
        ),
    ) {
        content(appearance) {
            appearance = it
            prefs.edit { putString("theme", it.name) }
        }
    }
}

@Composable
internal fun SynraPanel(
    modifier: Modifier = Modifier,
    raised: Boolean = false,
    content: @Composable ColumnScope.() -> Unit,
) {
    val colors = MaterialTheme.colorScheme
    Card(
        modifier = modifier,
        shape = MaterialTheme.shapes.medium,
        border = BorderStroke(1.dp, colors.outlineVariant),
        colors = CardDefaults.cardColors(
            containerColor = if (raised) colors.surfaceVariant else colors.surface,
            contentColor = colors.onSurface,
        ),
        content = content,
    )
}

@Composable
internal fun SynraButton(
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    enabled: Boolean = true,
    content: @Composable RowScope.() -> Unit,
) {
    Button(
        onClick, modifier.heightIn(min = 44.dp), enabled,
        shape = MaterialTheme.shapes.small,
        contentPadding = PaddingValues(horizontal = 16.dp, vertical = 10.dp),
        content = content,
    )
}

@Composable
internal fun SynraOutline(
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    enabled: Boolean = true,
    content: @Composable RowScope.() -> Unit,
) {
    val colors = MaterialTheme.colorScheme
    OutlinedButton(
        onClick, modifier.heightIn(min = 44.dp), enabled,
        shape = MaterialTheme.shapes.small,
        colors = ButtonDefaults.outlinedButtonColors(containerColor = colors.surface, contentColor = colors.onSurface),
        border = BorderStroke(1.dp, colors.outlineVariant),
        contentPadding = PaddingValues(horizontal = 12.dp, vertical = 10.dp),
        content = content,
    )
}
