package io.github.chatcarbo.cristogo

import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.activity.viewModels
import androidx.core.splashscreen.SplashScreen.Companion.installSplashScreen
import io.github.chatcarbo.cristogo.ui.CristoApp
import io.github.chatcarbo.cristogo.ui.CristoGoTheme

class MainActivity : ComponentActivity() {
    private val vm: PlannerViewModel by viewModels()

    override fun onCreate(savedInstanceState: Bundle?) {
        // Écran de démarrage (logo) affiché jusqu'à l'ouverture des données.
        installSplashScreen().setKeepOnScreenCondition { vm.state.value.loading }
        super.onCreate(savedInstanceState)
        enableEdgeToEdge()
        setContent {
            CristoGoTheme {
                CristoApp(vm)
            }
        }
    }
}
