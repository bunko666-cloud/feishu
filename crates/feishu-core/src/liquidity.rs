use crate::error::{FsError, FsResult};
use crate::fixed::Fixed;
use crate::model::{
    Cashflow13wOutput, CashflowWeekRow, LiquidityRatiosOutput, WorkingCapitalCccOutput,
};

pub fn cashflow_13w(
    opening_cash: Fixed,
    inflows: &[Fixed],
    outflows: &[Fixed],
    min_cash_buffer: Fixed,
) -> FsResult<Cashflow13wOutput> {
    if inflows.is_empty() || outflows.is_empty() {
        return Err(FsError::new("inflows and outflows must not be empty"));
    }
    if inflows.len() != outflows.len() {
        return Err(FsError::new(format!(
            "inflows length ({}) must match outflows length ({})",
            inflows.len(),
            outflows.len()
        )));
    }
    if inflows.len() > 52 {
        return Err(FsError::new("cashflow forecast supports at most 52 weeks"));
    }
    if min_cash_buffer.is_negative() {
        return Err(FsError::new("min_cash_buffer must be non-negative"));
    }

    let mut schedule = Vec::with_capacity(inflows.len());
    let mut running = opening_cash;
    let mut total_inflows = Fixed::ZERO;
    let mut total_outflows = Fixed::ZERO;
    let mut min_closing = Fixed(i128::MAX);
    let mut min_week = 1usize;
    let mut peak_shortfall = Fixed::ZERO;
    let mut weeks_below_buffer = 0usize;

    for (idx, (&inf, &outf)) in inflows.iter().zip(outflows.iter()).enumerate() {
        if inf.is_negative() || outf.is_negative() {
            return Err(FsError::new(format!(
                "week {} inflow/outflow must be non-negative",
                idx + 1
            )));
        }
        let open = running;
        let net = inf.checked_sub(outf)?;
        let close = open.checked_add(net)?;
        let below = close < min_cash_buffer;
        let shortfall = if below {
            min_cash_buffer.checked_sub(close)?
        } else {
            Fixed::ZERO
        };

        if below {
            weeks_below_buffer += 1;
            if shortfall > peak_shortfall {
                peak_shortfall = shortfall;
            }
        }
        if close < min_closing {
            min_closing = close;
            min_week = idx + 1;
        }

        total_inflows = total_inflows.checked_add(inf)?;
        total_outflows = total_outflows.checked_add(outf)?;
        running = close;

        schedule.push(CashflowWeekRow {
            week: idx + 1,
            opening_cash: open,
            inflow: inf,
            outflow: outf,
            net_flow: net,
            closing_cash: close,
            below_buffer: below,
            shortfall,
        });
    }

    let net_cash_change = total_inflows.checked_sub(total_outflows)?;
    let expected_ending = opening_cash.checked_add(net_cash_change)?;
    let residual = running.checked_sub(expected_ending)?;

    Ok(Cashflow13wOutput {
        weeks_count: inflows.len(),
        opening_cash,
        min_cash_buffer,
        total_inflows,
        total_outflows,
        net_cash_change,
        ending_cash: running,
        min_closing_cash: min_closing,
        min_cash_week: min_week,
        peak_shortfall,
        weeks_below_buffer,
        cash_conserved: residual.is_zero(),
        conservation_residual: residual,
        schedule,
    })
}

pub fn working_capital_ccc(
    inventory: Fixed,
    ar: Fixed,
    ap: Fixed,
    cogs: Fixed,
    revenue: Fixed,
    period_days: Fixed,
) -> FsResult<WorkingCapitalCccOutput> {
    if inventory.is_negative() || ar.is_negative() || ap.is_negative() {
        return Err(FsError::new("inventory, ar, and ap must be non-negative"));
    }
    if cogs <= Fixed::ZERO || revenue <= Fixed::ZERO || period_days <= Fixed::ZERO {
        return Err(FsError::new("cogs, revenue, and period_days must be strictly positive"));
    }

    let dio_days = inventory.checked_mul(period_days)?.checked_div(cogs)?;
    let dso_days = ar.checked_mul(period_days)?.checked_div(revenue)?;
    let dpo_days = ap.checked_mul(period_days)?.checked_div(cogs)?;
    let ccc_days = dio_days.checked_add(dso_days)?.checked_sub(dpo_days)?;
    let net_working_capital = inventory.checked_add(ar)?.checked_sub(ap)?;
    let cash_released_per_day_revenue = revenue.checked_div(period_days)?;
    let cash_released_per_day_cogs = cogs.checked_div(period_days)?;

    Ok(WorkingCapitalCccOutput {
        period_days,
        dio_days,
        dso_days,
        dpo_days,
        ccc_days,
        net_working_capital,
        cash_released_per_day_revenue,
        cash_released_per_day_cogs,
    })
}

pub fn liquidity_ratios(
    cash: Fixed,
    marketable_sec: Fixed,
    ar: Fixed,
    current_assets: Fixed,
    current_liabilities: Fixed,
    daily_burn: Fixed,
) -> FsResult<LiquidityRatiosOutput> {
    if cash.is_negative()
        || marketable_sec.is_negative()
        || ar.is_negative()
        || current_assets.is_negative()
        || daily_burn.is_negative()
    {
        return Err(FsError::new(
            "cash, marketable_sec, ar, current_assets, and daily_burn must be non-negative",
        ));
    }
    if current_liabilities <= Fixed::ZERO {
        return Err(FsError::new("current_liabilities must be strictly positive"));
    }

    let liquid_cash = cash.checked_add(marketable_sec)?;
    let quick_assets = liquid_cash.checked_add(ar)?;
    let current_ratio = current_assets.checked_div(current_liabilities)?;
    let quick_ratio = quick_assets.checked_div(current_liabilities)?;
    let cash_ratio = liquid_cash.checked_div(current_liabilities)?;
    let net_working_capital = current_assets.checked_sub(current_liabilities)?;
    let cash_runway_days = if daily_burn > Fixed::ZERO {
        Some(liquid_cash.checked_div(daily_burn)?)
    } else {
        None
    };

    Ok(LiquidityRatiosOutput {
        current_ratio,
        quick_ratio,
        cash_ratio,
        liquid_cash,
        net_working_capital,
        cash_runway_days,
    })
}
