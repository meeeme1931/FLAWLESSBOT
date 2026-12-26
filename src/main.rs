mod config;
mod error;
mod state;

use std::net::SocketAddr;
use axum::{routing::get, Router};
use poise::serenity_prelude as serenity;
use sqlx::postgres::PgPoolOptions;
use tracing_subscriber::{layer::SubscriberExt, util::SubscriberInitExt};

use crate::config::Config;
use crate::error::BotError;
use crate::state::BotState;

type PoiseError = Box<dyn std::error::Error + Send + Sync>;
type PoiseContext<'a> = poise::Context<'a, BotState, PoiseError>;

async fn health_check() -> &'static str {
    "ok"
}

/// Comprueba si el bot está en línea
#[poise::command(slash_command)]
async fn ping(ctx: PoiseContext<'_>) -> Result<(), PoiseError> {
    ctx.say("Pong! Bot conectado y funcionando.").await?;
    Ok(())
}

/// Muestra la lista de comandos disponibles
#[poise::command(slash_command)]
async fn help(ctx: PoiseContext<'_>) -> Result<(), PoiseError> {
    let texto = "**Comandos de FLAWLESSBOT:**\n\
        • `/ping` — Comprueba que el bot esté activo.\n\
        • `/help` — Muestra este menú de ayuda.\n\
        • `/serverinfo` — Información básica del servidor.\n\
        • `/userinfo [usuario]` — Información de un usuario.";
    ctx.say(texto).await?;
    Ok(())
}

/// Muestra información básica del servidor actual
#[poise::command(slash_command, guild_only)]
async fn serverinfo(ctx: PoiseContext<'_>) -> Result<(), PoiseError> {
    let guild_id = match ctx.guild_id() {
        Some(id) => id,
        None => {
            ctx.say("Este comando solo funciona dentro de un servidor.").await?;
            return Ok(());
        }
    };

    let (guild_name, member_count) = {
        match ctx.guild() {
            Some(g) => (g.name.clone(), g.member_count),
            None => ("Servidor".to_string(), 0),
        }
    };

    let respuesta = format!(
        "**Servidor:** {}\n**ID:** `{}`\n**Miembros:** {}",
        guild_name, guild_id, member_count
    );
    ctx.say(respuesta).await?;
    Ok(())
}

/// Muestra información básica de un usuario
#[poise::command(slash_command)]
async fn userinfo(
    ctx: PoiseContext<'_>,
    #[description = "Usuario a consultar"] user: Option<serenity::User>,
) -> Result<(), PoiseError> {
    let (user_name, user_id, is_bot) = {
        let target = user.as_ref().unwrap_or_else(|| ctx.author());
        (target.name.clone(), target.id, target.bot)
    };

    let respuesta = format!(
        "**Usuario:** {}\n**ID:** `{}`\n**¿Es bot?:** {}",
        user_name,
        user_id,
        if is_bot { "Sí" } else { "No" }
    );
    ctx.say(respuesta).await?;
    Ok(())
}

#[tokio::main]
async fn main() -> Result<(), BotError> {
    let _ = dotenvy::dotenv();

    tracing_subscriber::registry()
        .with(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "info".into()),
        )
        .with(tracing_subscriber::fmt::layer())
        .init();

    let cfg = Config::from_env().map_err(BotError::Config)?;

    let pool = PgPoolOptions::new()
        .max_connections(5)
        .connect(&cfg.database_url)
        .await
        .map_err(|e| BotError::Database(e.to_string()))?;

    sqlx::migrate!("./migrations")
        .run(&pool)
        .await
        .map_err(|e| BotError::Database(e.to_string()))?;

    let bot_state = BotState::new(cfg.clone(), pool);
    let dev_guild_id = cfg.dev_guild_id;

    let app = Router::new().route("/health", get(health_check));
    let addr = SocketAddr::from(([0, 0, 0, 0], cfg.port));

    tokio::spawn(async move {
        if let Ok(listener) = tokio::net::TcpListener::bind(addr).await {
            let _ = axum::serve(listener, app).await;
        }
    });

    tracing::info!("Servidor /health escuchando en el puerto {}", cfg.port);

    let framework = poise::Framework::builder()
        .options(poise::FrameworkOptions {
            commands: vec![ping(), help(), serverinfo(), userinfo()],
            ..Default::default()
        })
        .setup(move |ctx, ready, framework| {
            Box::pin(async move {
                tracing::info!("Bot conectado como {}", ready.user.name);
                if let Some(guild_id) = dev_guild_id {
                    poise::builtins::register_in_guild(
                        ctx,
                        &framework.options().commands,
                        serenity::GuildId::new(guild_id),
                    )
                    .await?;
                } else {
                    poise::builtins::register_globally(ctx, &framework.options().commands)
                        .await?;
                }
                Ok(bot_state)
            })
        })
        .build();

    let intents = serenity::GatewayIntents::non_privileged()
        | serenity::GatewayIntents::GUILD_MEMBERS
        | serenity::GatewayIntents::MESSAGE_CONTENT;

    let mut client = serenity::ClientBuilder::new(cfg.discord_token, intents)
        .framework(framework)
        .await
        .map_err(|e| BotError::Internal(e.to_string()))?;

    let shard_manager = client.shard_manager.clone();
    tokio::spawn(async move {
        let _ = tokio::signal::ctrl_c().await;
        shard_manager.shutdown_all().await;
    });

    client
        .start()
        .await
        .map_err(|e| BotError::Internal(e.to_string()))?;

    Ok(())
}
