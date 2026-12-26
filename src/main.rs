mod config;
mod error;
mod state;

use std::net::SocketAddr;
use axum::{routing::get, Router};
use poise::serenity_prelude::{self as serenity, CreateAllowedMentions};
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

async fn user_has_perm(
    ctx: &PoiseContext<'_>,
    guild_id: serenity::GuildId,
    perm: serenity::Permissions,
) -> bool {
    match guild_id.member(ctx.http(), ctx.author().id).await {
        Ok(member) => {
            if let Some(guild) = ctx.guild() {
                guild
                    .user_permissions_in(
                        ctx.guild_channel()
                            .await
                            .as_ref()
                            .map(|c| c.base())
                            .unwrap_or_else(|| {
                                guild.channels.values().next().unwrap()
                            }),
                        &member,
                    )
                    .contains(perm)
            } else {
                false
            }
        }
        Err(_) => false,
    }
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
        • `/userinfo [usuario]` — Información de un usuario.\n\
        • `/avatar [usuario]` — Muestra el avatar de un usuario.\n\
        • `/say <mensaje>` — Envía un mensaje con el bot.\n\
        • `/kick <usuario> [razon]` — Expulsa a un miembro.\n\
        • `/ban <usuario> [razon]` — Banea a un miembro.\n\
        • `/unban <user_id>` — Quita el baneo por ID de usuario.\n\
        • `/timeout <usuario> <minutos> [razon]` — Aísla temporalmente a un miembro.";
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

    let (guild_name, member_count) = match ctx.guild() {
        Some(g) => (g.name.clone(), g.member_count),
        None => ("Servidor".to_string(), 0),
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

/// Muestra el avatar de un usuario
#[poise::command(slash_command)]
async fn avatar(
    ctx: PoiseContext<'_>,
    #[description = "Usuario"] user: Option<serenity::User>,
) -> Result<(), PoiseError> {
    let (user_name, avatar_url) = {
        let target = user.as_ref().unwrap_or_else(|| ctx.author());
        (target.name.clone(), target.face())
    };
    ctx.say(format!("**Avatar de {}:**\n{}", user_name, avatar_url)).await?;
    Ok(())
}

/// Envía un mensaje como el bot en este canal
#[poise::command(slash_command, guild_only)]
async fn say(
    ctx: PoiseContext<'_>,
    #[description = "Texto que dirá el bot"] mensaje: String,
) -> Result<(), PoiseError> {
    let guild_id = match ctx.guild_id() {
        Some(id) => id,
        None => return Ok(()),
    };

    if !user_has_perm(&ctx, guild_id, serenity::Permissions::MANAGE_MESSAGES).await {
        ctx.say("Necesitas el permiso **Gestionar mensajes** para usar `/say`.").await?;
        return Ok(());
    }

    let clean_msg = mensaje.trim();
    if clean_msg.is_empty() {
        ctx.say("Escribe un mensaje no vacío.").await?;
        return Ok(());
    }

    let builder = poise::CreateReply::default()
        .content(clean_msg)
        .allowed_mentions(CreateAllowedMentions::new());
    ctx.send(builder).await?;
    Ok(())
}

/// Expulsa a un miembro del servidor
#[poise::command(slash_command, guild_only)]
async fn kick(
    ctx: PoiseContext<'_>,
    #[description = "Miembro a expulsar"] user: serenity::User,
    #[description = "Motivo de la expulsión"] razon: Option<String>,
) -> Result<(), PoiseError> {
    let guild_id = match ctx.guild_id() {
        Some(id) => id,
        None => return Ok(()),
    };

    if !user_has_perm(&ctx, guild_id, serenity::Permissions::KICK_MEMBERS).await {
        ctx.say("Necesitas el permiso **Expulsar miembros**.").await?;
        return Ok(());
    }

    let bot_id = ctx.cache().current_user().id;
    if user.id == ctx.author().id || user.id == bot_id {
        ctx.say("No puedes expulsar a este usuario.").await?;
        return Ok(());
    }

    let motivo = razon.unwrap_or_else(|| "Sin motivo especificado".to_string());
    let res = guild_id.kick_with_reason(ctx.http(), user.id, &motivo).await;

    match res {
        Ok(_) => {
            ctx.say(format!("**{}** (`{}`) fue expulsado. Motivo: {}", user.name, user.id, motivo))
                .await?;
        }
        Err(e) => {
            ctx.say(format!("No pude expulsar a **{}**: {}", user.name, e)).await?;
        }
    }
    Ok(())
}

/// Banea a un miembro del servidor
#[poise::command(slash_command, guild_only)]
async fn ban(
    ctx: PoiseContext<'_>,
    #[description = "Miembro a banear"] user: serenity::User,
    #[description = "Motivo del baneo"] razon: Option<String>,
) -> Result<(), PoiseError> {
    let guild_id = match ctx.guild_id() {
        Some(id) => id,
        None => return Ok(()),
    };

    if !user_has_perm(&ctx, guild_id, serenity::Permissions::BAN_MEMBERS).await {
        ctx.say("Necesitas el permiso **Banear miembros**.").await?;
        return Ok(());
    }

    let bot_id = ctx.cache().current_user().id;
    if user.id == ctx.author().id || user.id == bot_id {
        ctx.say("No puedes banear a este usuario.").await?;
        return Ok(());
    }

    let motivo = razon.unwrap_or_else(|| "Sin motivo especificado".to_string());
    match guild_id.ban(ctx.http(), user.id, 0, Some(&motivo)).await {
        Ok(_) => {
            ctx.say(format!("**{}** (`{}`) fue baneado. Motivo: {}", user.name, user.id, motivo))
                .await?;
        }
        Err(e) => {
            ctx.say(format!("No pude banear a **{}**: {}", user.name, e)).await?;
        }
    }
    Ok(())
}

/// Quita el baneo a un usuario mediante su ID numérico
#[poise::command(slash_command, guild_only)]
async fn unban(
    ctx: PoiseContext<'_>,
    #[description = "ID de usuario a desbanear"] user_id: String,
) -> Result<(), PoiseError> {
    let guild_id = match ctx.guild_id() {
        Some(id) => id,
        None => return Ok(()),
    };

    if !user_has_perm(&ctx, guild_id, serenity::Permissions::BAN_MEMBERS).await {
        ctx.say("Necesitas el permiso **Banear miembros**.").await?;
        return Ok(());
    }

    let parsed_id: u64 = match user_id.trim().parse() {
        Ok(id) => id,
        Err(_) => {
            ctx.say("Escribe un ID numérico válido.").await?;
            return Ok(());
        }
    };

    let target_id = serenity::UserId::new(parsed_id);
    match guild_id.unban(ctx.http(), target_id).await {
        Ok(_) => {
            ctx.say(format!("Usuario con ID `{}` desbaneado.", target_id)).await?;
        }
        Err(e) => {
            ctx.say(format!("No pude desbanear el ID `{}`: {}", target_id, e)).await?;
        }
    }
    Ok(())
}

/// Aísla temporalmente (timeout) a un miembro en minutos
#[poise::command(slash_command, guild_only)]
async fn timeout(
    ctx: PoiseContext<'_>,
    #[description = "Miembro a aislar"] user: serenity::User,
    #[description = "Duración en minutos (1 a 40320)"] minutos: i64,
    #[description = "Motivo"] razon: Option<String>,
) -> Result<(), PoiseError> {
    let guild_id = match ctx.guild_id() {
        Some(id) => id,
        None => return Ok(()),
    };

    if !user_has_perm(&ctx, guild_id, serenity::Permissions::MODERATE_MEMBERS).await {
        ctx.say("Necesitas el permiso **Moderar miembros**.").await?;
        return Ok(());
    }

    if !(1..=40320).contains(&minutos) {
        ctx.say("La duración debe estar entre **1** y **40320** minutos (28 días).").await?;
        return Ok(());
    }

    let until = serenity::Timestamp::from_unix_timestamp(
        serenity::Timestamp::now().unix_timestamp() + minutos * 60,
    )
    .map_err(|e| BotError::Internal(e.to_string()))?;

    let motivo = razon.unwrap_or_else(|| "Sin motivo especificado".to_string());
    let edit_member = serenity::EditMember::new()
        .disable_communication_until(until.format())
        .audit_log_reason(&motivo);

    match guild_id.edit_member(ctx.http(), user.id, edit_member).await {
        Ok(_) => {
            ctx.say(format!(
                "**{}** (`{}`) aislado por **{} min**. Motivo: {}",
                user.name, user.id, minutos, motivo
            ))
            .await?;
        }
        Err(e) => {
            ctx.say(format!("No pude aplicar timeout a **{}**: {}", user.name, e)).await?;
        }
    }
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
            commands: vec![
                ping(),
                help(),
                serverinfo(),
                userinfo(),
                avatar(),
                say(),
                kick(),
                ban(),
                unban(),
                timeout(),
            ],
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
